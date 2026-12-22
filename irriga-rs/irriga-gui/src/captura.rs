use eframe::{
    egui_wgpu::{capture::CaptureState, Renderer, RendererOptions, ScreenDescriptor},
    wgpu,
};
use irriga_core::{Dados, Projeto};
use std::{path::Path, sync::mpsc, time::Duration};

use crate::{app::App, Opcoes, TAMANHO};

pub fn salvar(
    opcoes: &Opcoes,
    dados: Dados,
    projeto: Projeto,
    caminho: &Path,
) -> Result<(), String> {
    let instancia =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adaptador =
        pollster::block_on(instancia.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .map_err(|e| format!("Nenhum adaptador gráfico para captura sem janela: {e}"))?;
    let (gpu, fila) =
        pollster::block_on(adaptador.request_device(&wgpu::DeviceDescriptor::default()))
            .map_err(|e| format!("Não foi possível iniciar o renderizador de captura: {e}"))?;

    let ctx = egui::Context::default();
    let mut app = App::novo(&ctx, opcoes, dados, projeto);
    ctx.all_styles_mut(|s| s.animation_time = 0.0);
    let [largura, altura] = TAMANHO;
    let entrada = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(largura as f32, altura as f32),
        )),
        ..Default::default()
    };
    let mut quadro = ctx.run_ui(entrada, |ui| app.desenhar(ui));
    let primitivas = ctx.tessellate(quadro.shapes, quadro.pixels_per_point);

    let formato = wgpu::TextureFormat::Rgba8Unorm;
    let dimensoes = wgpu::Extent3d {
        width: largura,
        height: altura,
        depth_or_array_layers: 1,
    };
    let mut captura = CaptureState::new(&gpu, dimensoes, formato);
    let mut renderer = Renderer::new(&gpu, formato, RendererOptions::PREDICTABLE);
    for (id, deltas) in quadro.textures_delta.set.drain() {
        for delta in deltas {
            renderer.update_texture(&gpu, &fila, id, &delta);
        }
    }

    let tela = ScreenDescriptor {
        size_in_pixels: TAMANHO,
        pixels_per_point: quadro.pixels_per_point,
    };
    let mut encoder = gpu.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let comandos = renderer.update_buffers(&gpu, &fila, &mut encoder, &primitivas, &tela);
    {
        let destino = captura
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut passe = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &destino,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            })
            .forget_lifetime();
        renderer.render(&mut passe, &primitivas, &tela);
    }

    let buffer = captura.copy_textures(&gpu, None, &mut encoder);
    let submissao = fila.submit(comandos.into_iter().chain([encoder.finish()]));
    for id in quadro.textures_delta.free.drain() {
        renderer.free_texture(&id);
    }
    let (enviar, receber) = mpsc::sync_channel(1);
    captura.read_screen_rgba(
        buffer,
        vec![egui::ScreenshotCallback::new(move |imagem| {
            let _ = enviar.send(imagem);
        })],
    );
    gpu.poll(wgpu::PollType::Wait {
        submission_index: Some(submissao),
        timeout: Some(Duration::from_secs(15)),
    })
    .map_err(|e| format!("Falha ao renderizar o quadro: {e}"))?;
    let imagem = receber
        .recv_timeout(Duration::from_secs(2))
        .map_err(|e| format!("Falha ao ler o quadro: {e}"))?;
    let rgba: Vec<u8> = imagem
        .pixels()
        .iter()
        .flat_map(|p| p.to_srgba_unmultiplied())
        .collect();
    image::save_buffer_with_format(
        caminho,
        &rgba,
        largura,
        altura,
        image::ColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .map_err(|e| format!("{}: {e}", caminho.display()))
}
