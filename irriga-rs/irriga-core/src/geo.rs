//! Geometria plana em UTM (metros): polígono, linha, grade de 1 m e DEM (pixel mais próximo).
//! Implementado (Claude). Reproduz shapely/rasterio como usados em scripts/simulador.py.
use serde::{Deserialize, Serialize};

pub type Pt = [f64; 2];

/// Arredondamento igual ao `round()` do Python/numpy (meio para o par).
pub fn round_py(x: f64) -> f64 {
    x.round_ties_even()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Poligono(pub Vec<Pt>);

impl Poligono {
    /// Ponto estritamente dentro (ray casting). Pontos exatamente na borda: indefinido (como shapely, raro).
    pub fn contem(&self, x: f64, y: f64) -> bool {
        let p = &self.0;
        let n = p.len();
        let mut dentro = false;
        let mut j = n - 1;
        for i in 0..n {
            let (xi, yi) = (p[i][0], p[i][1]);
            let (xj, yj) = (p[j][0], p[j][1]);
            if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                dentro = !dentro;
            }
            j = i;
        }
        dentro
    }
    /// Área (m²) pela fórmula do laço (shoelace).
    pub fn area(&self) -> f64 {
        let p = &self.0;
        let n = p.len();
        (0..n)
            .map(|i| {
                let j = (i + 1) % n;
                p[i][0] * p[j][1] - p[j][0] * p[i][1]
            })
            .sum::<f64>()
            .abs()
            / 2.0
    }
    /// Intervalos de parâmetro t ∈ [0, 1] do segmento a→b que ficam DENTRO do polígono (ordenados).
    pub fn intervalos_dentro(&self, a: Pt, b: Pt) -> Vec<(f64, f64)> {
        let p = &self.0;
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let mut ts = vec![0.0, 1.0];
        for w in p.windows(2) {
            let (c, e) = (w[0], w[1]);
            let (ex, ey) = (e[0] - c[0], e[1] - c[1]);
            let den = dx * ey - dy * ex;
            if den.abs() < 1e-12 {
                continue;
            }
            let t = ((c[0] - a[0]) * ey - (c[1] - a[1]) * ex) / den;
            let u = ((c[0] - a[0]) * dy - (c[1] - a[1]) * dx) / den;
            if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
                ts.push(t);
            }
        }
        ts.sort_by(f64::total_cmp);
        ts.dedup_by(|x, y| (*x - *y).abs() < 1e-12);
        ts.windows(2)
            .filter(|w| {
                let m = (w[0] + w[1]) / 2.0;
                self.contem(a[0] + dx * m, a[1] + dy * m)
            })
            .map(|w| (w[0], w[1]))
            .collect()
    }
    pub fn limites(&self) -> (f64, f64, f64, f64) {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for p in &self.0 {
            x0 = x0.min(p[0]);
            y0 = y0.min(p[1]);
            x1 = x1.max(p[0]);
            y1 = y1.max(p[1]);
        }
        (x0, y0, x1, y1)
    }
    pub fn borda(&self) -> Linha {
        Linha(self.0.clone())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Linha(pub Vec<Pt>);

impl Linha {
    /// Ponto da linha mais próximo de `p` (para "a bomba anda pela margem").
    pub fn mais_proximo(&self, p: Pt) -> Pt {
        let mut melhor = self.0[0];
        let mut dmin = f64::MAX;
        for w in self.0.windows(2) {
            let (a, b) = (w[0], w[1]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l2 = dx * dx + dy * dy;
            let t = if l2 > 0.0 {
                (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let q = [a[0] + t * dx, a[1] + t * dy];
            let d = (q[0] - p[0]).hypot(q[1] - p[1]);
            if d < dmin {
                dmin = d;
                melhor = q;
            }
        }
        melhor
    }
}

/// Geometria do sítio (testes/dados/geo.json).
#[derive(Debug, Clone, Deserialize)]
pub struct Geo {
    pub lavoura: Poligono,
    pub corrego: Linha,
    pub brejo: Poligono,
}

impl Geo {
    /// Margem onde a bomba pode ficar: córrego + borda do brejo.
    pub fn margem_mais_proxima(&self, p: Pt) -> Pt {
        let a = self.corrego.mais_proximo(p);
        let b = self.brejo.borda().mais_proximo(p);
        if (a[0] - p[0]).hypot(a[1] - p[1]) <= (b[0] - p[0]).hypot(b[1] - p[1]) {
            a
        } else {
            b
        }
    }
}

/// Grade regular de 1 m. Centros: x = x0 + i·passo, y = y0 + j·passo; j = 0 é o SUL.
#[derive(Debug, Clone)]
pub struct Grade {
    pub x0: f64,
    pub y0: f64,
    pub passo: f64,
    pub nx: usize,
    pub ny: usize,
    /// dentro[j * nx + i]: centro dentro da lavoura
    pub dentro: Vec<bool>,
}

impl Grade {
    /// Igual ao Python: xs = arange(x0 − m, x1 + m, 1) + 0,5 (idem y).
    pub fn da_lavoura(lavoura: &Poligono, margem: f64) -> Self {
        let (bx0, by0, bx1, by1) = lavoura.limites();
        let nx = ((bx1 + margem) - (bx0 - margem)).ceil() as usize;
        let ny = ((by1 + margem) - (by0 - margem)).ceil() as usize;
        let (x0, y0) = (bx0 - margem + 0.5, by0 - margem + 0.5);
        let mut dentro = vec![false; nx * ny];
        for j in 0..ny {
            for i in 0..nx {
                dentro[j * nx + i] = lavoura.contem(x0 + i as f64, y0 + j as f64);
            }
        }
        Grade {
            x0,
            y0,
            passo: 1.0,
            nx,
            ny,
            dentro,
        }
    }
    pub fn n_dentro(&self) -> usize {
        self.dentro.iter().filter(|d| **d).count()
    }
    /// Extensão (esquerda, direita, baixo, cima) das bordas das células.
    pub fn extensao(&self) -> (f64, f64, f64, f64) {
        (
            self.x0 - 0.5,
            self.x0 + self.nx as f64 - 0.5,
            self.y0 - 0.5,
            self.y0 + self.ny as f64 - 0.5,
        )
    }
}

/// DEM (testes/dados/dem.json): transformação afim estilo GDAL [a, b, c, d, e, f].
#[derive(Debug, Clone, Deserialize)]
pub struct Dem {
    pub transform: [f64; 6],
    pub largura: usize,
    pub altura: usize,
    pub valores: Vec<Vec<f64>>,
}

impl Dem {
    /// Pixel que contém (x, y) – como rasterio.sample.
    pub fn amostra(&self, x: f64, y: f64) -> f64 {
        let t = &self.transform;
        let col = ((x - t[2]) / t[0])
            .floor()
            .clamp(0.0, (self.largura - 1) as f64) as usize;
        let lin = ((y - t[5]) / t[4])
            .floor()
            .clamp(0.0, (self.altura - 1) as f64) as usize;
        self.valores[lin][col]
    }
    /// Cota usada nos cálculos: o Python arredonda x, y para o metro (round) antes de amostrar.
    pub fn cota(&self, x: f64, y: f64) -> f64 {
        self.amostra(round_py(x), round_py(y))
    }
}
