use irriga_core::{
    geo::Pt,
    hidraulica::{HidCanhao, Trecho},
    materiais, Dados, Intensidade, Mapa, Metricas, Projeto, Rede, Resultado, ResultadoCanhao,
};
use std::{
    cell::Cell,
    f64::consts::PI,
    panic::{self, AssertUnwindSafe},
    sync::{mpsc, Arc, Mutex, Once},
};

pub trait Motor {
    fn simular(&self, d: &Dados, p: &Projeto, vento: bool) -> Resultado;
}

pub struct MotorReal;

impl Motor for MotorReal {
    fn simular(&self, d: &Dados, p: &Projeto, vento: bool) -> Resultado {
        irriga_core::simular(d, p, vento)
    }
}

pub struct MotorFalso;

impl Motor for MotorFalso {
    fn simular(&self, d: &Dados, p: &Projeto, vento: bool) -> Resultado {
        const P: f64 = 28.0;
        const R: f64 = 28.0;
        let area = PI * R * R;
        let mut rede = Rede {
            pontos: vec![p.bomba],
            ..Default::default()
        };
        let mut mapa = Mapa::zeros(&d.grade);
        let mut canhoes = Vec::with_capacity(p.canhoes.len());
        let altitude_bomba = d.dem.cota(p.bomba[0], p.bomba[1]);
        let vib = d.cfg.solo.vib_mm_h.base.unwrap_or(15.0);

        for (i, c) in p.canhoes.iter().enumerate() {
            let q = p
                .modelo(&c.modelo)
                .map_or(18.0, |m| {
                    m.vazao_m3h * (P / m.pressao_nominal_mca.max(0.1)).sqrt()
                })
                .max(0.1);
            let h = P + (d.dem.cota(c.x, c.y) - altitude_bomba).max(0.0) + 4.0;
            let l = (c.x - p.bomba[0]).hypot(c.y - p.bomba[1]) * d.cfg.tubos.folga_desenho;
            rede.pontos.push([c.x, c.y]);
            rede.trechos.push(Trecho {
                i: 0,
                j: i + 1,
                l_m: l,
                l75_m: if p.p_alvo > P { l } else { 0.0 },
            });
            rede.canhoes.push(HidCanhao {
                q_m3h: q,
                h_mca: h,
                p_mca: P,
                r_m: R,
            });
            let desloc = if vento {
                R * d.cfg.layout.vento_desloc_frac_raio * std::f64::consts::FRAC_1_SQRT_2
            } else {
                0.0
            };
            cone(&mut mapa, &d.grade, [c.x - desloc, c.y - desloc], R);
            let media = 1000.0 * q / area;
            let risco = if media <= 0.8 * vib {
                "ok"
            } else if media <= vib {
                "atenção"
            } else {
                "escoamento"
            };
            canhoes.push(ResultadoCanhao {
                q_m3h: q,
                h_mca: h,
                p_mca: P,
                r_m: R,
                setor_ini: 0.0,
                setor_larg: 360.0,
                t_h: 0.0,
                intensidade: Intensidade {
                    media_mm_h: media,
                    pico_mm_h: 3.0 * media,
                },
                risco_escoamento: risco,
            });
        }

        let (soma, n) = mapa
            .valores
            .iter()
            .zip(&d.grade.dentro)
            .filter(|(_, dentro)| **dentro)
            .fold((0.0, 0), |(soma, n), (mm, _)| (soma + mm, n + 1));
        let escala = if soma > 0.0 {
            d.demanda.lamina_bruta_mm * n as f64 / soma
        } else {
            0.0
        };
        for mm in &mut mapa.valores {
            *mm *= escala;
        }

        let mut horas = 0.0;
        let mut gasolina = 0.0;
        let rendimento = d.cfg.bomba.rendimento.base.unwrap_or(0.5);
        let consumo = d.cfg.bomba.consumo_l_kwh.media();
        for c in &mut canhoes {
            c.t_h = escala * area / (3.0 * 1000.0 * c.q_m3h);
            horas += c.t_h;
            gasolina += 9.81 * c.q_m3h / 3600.0 * c.h_mca / rendimento * c.t_h * consumo;
        }
        let metricas = metricas(&mapa, &d.grade);
        let materiais = materiais::materiais(&d.cfg, p, &rede.trechos);
        Resultado {
            area_irrigada_m2: d.grade.n_dentro() as f64,
            rede,
            canhoes,
            mapa,
            metricas,
            horas_por_rega: horas,
            gasolina_l_por_rega: gasolina,
            materiais,
        }
    }
}

fn cone(mapa: &mut Mapa, g: &irriga_core::Grade, centro: Pt, raio: f64) {
    let indices = |centro: f64, origem: f64, n: usize| {
        let primeiro = ((centro - raio - origem) / g.passo).ceil() as usize;
        let fim = (((centro + raio - origem) / g.passo).floor() + 1.0) as usize;
        primeiro.min(n)..fim.min(n)
    };
    let xs = indices(centro[0], g.x0, g.nx);
    let ys = indices(centro[1], g.y0, g.ny);
    for j in ys {
        let dy = g.y0 + j as f64 * g.passo - centro[1];
        for i in xs.clone() {
            let dx = g.x0 + i as f64 * g.passo - centro[0];
            mapa.valores[j * g.nx + i] += (1.0 - dx.hypot(dy) / raio).max(0.0);
        }
    }
}

fn metricas(mapa: &Mapa, g: &irriga_core::Grade) -> Metricas {
    let mut dentro = Vec::new();
    let mut fora = 0.0;
    for (&mm, &dentro_da_lavoura) in mapa.valores.iter().zip(&g.dentro) {
        if dentro_da_lavoura {
            dentro.push(mm);
        } else {
            fora += mm;
        }
    }
    let soma = dentro.iter().sum::<f64>();
    if soma <= 0.0 {
        return Metricas {
            seca: 1.0,
            ..Default::default()
        };
    }
    let media = soma / dentro.len() as f64;
    let cuc = 1.0 - dentro.iter().map(|mm| (mm - media).abs()).sum::<f64>() / soma;
    let seca = dentro.iter().filter(|&&mm| mm < media * 0.5).count() as f64 / dentro.len() as f64;
    let quarto = dentro.len() / 4;
    let du = if quarto > 0 {
        let (menores, _, _) = dentro.select_nth_unstable_by(quarto, f64::total_cmp);
        menores.iter().sum::<f64>() / (quarto as f64 * media)
    } else {
        0.0
    };
    Metricas {
        cuc,
        du,
        seca,
        fora: fora / (soma + fora),
    }
}

#[derive(Clone, Copy)]
pub enum Origem {
    Real,
    Falso,
    Fallback,
}

pub struct Simulacao {
    pub revisao: u64,
    pub resultado: Resultado,
    pub imagem: egui::ColorImage,
    pub origem: Origem,
}

pub fn calcular(d: &Dados, p: &Projeto, vento: bool, falso: bool, revisao: u64) -> Simulacao {
    static INSTALAR_HOOK: Once = Once::new();
    thread_local! { static NO_MOTOR_REAL: Cell<bool> = const { Cell::new(false) }; }

    let (resultado, origem) = if falso {
        (MotorFalso.simular(d, p, vento), Origem::Falso)
    } else {
        INSTALAR_HOOK.call_once(|| {
            let anterior = panic::take_hook();
            panic::set_hook(Box::new(move |info| {
                if !NO_MOTOR_REAL.get() {
                    anterior(info);
                }
            }));
        });
        NO_MOTOR_REAL.set(true);
        let tentativa = panic::catch_unwind(AssertUnwindSafe(|| MotorReal.simular(d, p, vento)));
        NO_MOTOR_REAL.set(false);
        match tentativa {
            Ok(r) => (r, Origem::Real),
            Err(_) => (MotorFalso.simular(d, p, vento), Origem::Fallback),
        }
    };
    let imagem = crate::mapa::imagem_lamina(d, &resultado);
    Simulacao {
        revisao,
        resultado,
        imagem,
        origem,
    }
}

struct Pedido {
    projeto: Projeto,
    vento: bool,
    revisao: u64,
}

pub struct Trabalhador {
    pendente: Arc<Mutex<Option<Pedido>>>,
    despertar: mpsc::SyncSender<()>,
    pub respostas: mpsc::Receiver<Simulacao>,
}

impl Trabalhador {
    pub fn iniciar(dados: Arc<Dados>, falso: bool, ctx: egui::Context) -> Self {
        let pendente = Arc::new(Mutex::new(None::<Pedido>));
        let (despertar, trabalho) = mpsc::sync_channel(1);
        let (entregar, respostas) = mpsc::channel();
        let proximo = Arc::clone(&pendente);
        std::thread::spawn(move || {
            while trabalho.recv().is_ok() {
                let pedido = proximo.lock().expect("pedido de simulação").take();
                if let Some(pedido) = pedido {
                    let simulacao =
                        calcular(&dados, &pedido.projeto, pedido.vento, falso, pedido.revisao);
                    if entregar.send(simulacao).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            }
        });
        Self {
            pendente,
            despertar,
            respostas,
        }
    }

    pub fn solicitar(&self, projeto: &Projeto, vento: bool, revisao: u64) {
        *self.pendente.lock().expect("pedido de simulação") = Some(Pedido {
            projeto: projeto.clone(),
            vento,
            revisao,
        });
        // Um único aviso pendente basta. O trabalhador sempre pega o pedido mais recente.
        let _ = self.despertar.try_send(());
    }
}
