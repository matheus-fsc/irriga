pub fn gerar() -> egui::IconData {
    const LADO: u32 = 64;
    let mut rgba = Vec::with_capacity((LADO * LADO * 4) as usize);
    for y in 0..LADO {
        for x in 0..LADO {
            let (x, y) = (x as f32 + 0.5 - 32.0, y as f32 + 0.5);
            let largura = if y < 35.0 {
                ((y - 9.0) / 26.0).clamp(0.0, 1.0).powf(0.82) * 17.0
            } else {
                (1.0 - ((y - 35.0) / 20.0).powi(2)).max(0.0).sqrt() * 17.0
            };
            let alpha = ((largura - x.abs()) * 255.0).clamp(0.0, 255.0) as u8;
            let brilho = (((x + 6.0) / 4.5).powi(2) + ((y - 34.0) / 9.0).powi(2)).sqrt();
            let azul = if brilho < 1.0 {
                [157, 219, 253]
            } else {
                [74, 163, 223]
            };
            rgba.extend([azul[0], azul[1], azul[2], alpha]);
        }
    }
    egui::IconData {
        rgba,
        width: LADO,
        height: LADO,
    }
}
