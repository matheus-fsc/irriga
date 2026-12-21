"""SIMULADOR INTERATIVO DA IRRIGAÇÃO (Python + matplotlib, roda offline).

    .venv/bin/python scripts/simulador.py

O que faz:
  * Mostra a lavoura sobre o satélite (Esri z18 baixado em dados/), córrego, brejo e a lâmina de água.
  * Canhões (Phelps 619) nas posições do projeto escolhido (dados/layout.json).
  * A linha de cano é refeita sozinha: árvore mínima ligando a bomba a todos os canhões.
    Cano 50 mm rosqueável; 75 mm só nos trechos necessários para a pressão alvo (controle deslizante).
  * Em cada posição: pressão (conta à mão Hazen-Williams, mesma do relatório), vazão e RAIO REAL
    (raio ∝ P^0,3 – ESTIMATIVA). Canhão no canto gira só no setor que cai dentro da lavoura.
  * Lâmina por rega, CUC, DU, área seca, água fora, horas de bomba, trocas por dia e a LISTA DE COMPRA
    (desconta os 168 m de 50 mm que já existem).

Mouse:
  * arrastar canhão (triângulo vermelho)  → muda a posição
  * arrastar a bomba (quadrado)           → anda pela margem do córrego/brejo
  * botão direito no vazio                → novo canhão
  * botão direito num canhão              → remove
Controle "pressão alvo": a rede põe 75 mm só no caminho dos canhões que ficariam abaixo dela
(maior pressão = maior raio = mais cano 75 mm). Botões: "Padrão 25" volta a 25 mca;
        "Salvar" grava saidas/simulador_layout.json e saidas/simulador_materiais.csv.
"""
import csv
import json
import math
from functools import lru_cache

import matplotlib
matplotlib.use("TkAgg")
import geopandas as gpd
import matplotlib.pyplot as plt
import numpy as np
import rasterio
import shapely
from matplotlib.widgets import Button, CheckButtons, Slider
from PIL import Image
from pyproj import Transformer
from scipy.sparse.csgraph import minimum_spanning_tree, shortest_path
from shapely.geometry import Point
from shapely.ops import nearest_points

from comum import CFG, DADOS, EPSG, SAIDAS, coef_emissor, ler_json, ponto_operacao_manual, raio_na_pressao

A, T, M, L, PR = CFG["aspersor_A"], CFG["tubos"], CFG["movel"], CFG["layout"], CFG["precos"]
K = coef_emissor(A)
D50, D75 = T["opcoes"]["50"]["d_int_mm"], T["opcoes"]["75"]["d_int_mm"]
FOLGA = T["folga_desenho"]
EXIST_50 = M["cano_50_existente_m"]

G = DADOS / "geometria.gpkg"
area = gpd.read_file(G, layer="area").geometry[0]
corrego = gpd.read_file(G, layer="corrego").geometry[0]
brejo = gpd.read_file(G, layer="brejo_area").geometry[0]
margem = shapely.union(corrego, brejo.exterior)
dem = rasterio.open(DADOS / "dem_utm.tif")
demanda = ler_json("demanda.json")
lay = ler_json("layout.json")


def cota(x, y):
    return float(next(dem.sample([(x, y)]))[0])


# ---------------------------------------------------------------- lâmina da rega (projeto)
EF = sum(CFG["irrigacao"]["eficiencia"].values()) / 2
TR = demanda["turno_rega_dias"]["base"]
LAMINA = TR * demanda["etc_projeto_mm_dia"] / EF          # mm brutos por rega

# ---------------------------------------------------------------- grade de 1 m
x0, y0, x1, y1 = area.bounds
MARG = 40
xs = np.arange(x0 - MARG, x1 + MARG, 1.0) + 0.5
ys = np.arange(y0 - MARG, y1 + MARG, 1.0) + 0.5
XX, YY = np.meshgrid(xs, ys)
DENTRO = shapely.contains_xy(area, XX, YY)
EXT = (xs[0] - .5, xs[-1] + .5, ys[0] - .5, ys[-1] + .5)


# ---------------------------------------------------------------- satélite reprojetado p/ UTM (cache)
def satelite_utm():
    cache = DADOS / "satelite_utm.npz"
    if cache.exists():
        d = np.load(cache); return d["img"], tuple(d["ext"])
    s = ler_json("satelite.json")
    img = np.asarray(Image.open(DADOS / s["arquivo"]).convert("RGB"))
    to_m = Transformer.from_crs(4326, 3857, always_xy=True)
    to_merc = Transformer.from_crs(EPSG, 3857, always_xy=True)
    mx0, my1 = to_m.transform(s["oeste"], s["norte"]); mx1, my0 = to_m.transform(s["leste"], s["sul"])
    gx = np.arange(EXT[0], EXT[1], 0.5); gy = np.arange(EXT[2], EXT[3], 0.5)
    GX, GY = np.meshgrid(gx, gy)
    MX, MY = to_merc.transform(GX, GY)
    c = ((MX - mx0) / (mx1 - mx0) * img.shape[1]).astype(int)
    r = ((my1 - MY) / (my1 - my0) * img.shape[0]).astype(int)
    ok = (c >= 0) & (c < img.shape[1]) & (r >= 0) & (r < img.shape[0])
    out = np.full(GX.shape + (3,), 200, dtype=np.uint8)
    out[ok] = img[r[ok], c[ok]]
    np.savez_compressed(cache, img=out, ext=np.array(EXT))
    return out, EXT


# ---------------------------------------------------------------- canhão
@lru_cache(maxsize=4096)
def setor(xr, yr, Rr):
    """Maior arco de direções ≥70 % dentro da lavoura (mín. 180°). Devolve (início°, largura°)."""
    x, y, R = xr / 2, yr / 2, Rr / 2
    angs = np.arange(0, 360, 5); rr = np.linspace(0.15 * R, R, 10)
    bons = shapely.contains_xy(area, x + np.outer(np.cos(np.radians(angs)), rr),
                               y + np.outer(np.sin(np.radians(angs)), rr)).mean(axis=1) >= 0.7
    if bons.all() or not bons.any():
        return 0.0, 360.0
    k = int(np.argmin(bons)); rot = np.roll(bons, -k); best, i = (0, 0), 0
    while i < len(rot):
        if rot[i]:
            j = i
            while j < len(rot) and rot[j]:
                j += 1
            if j - i > best[1] - best[0]:
                best = (i, j)
            i = j
        else:
            i += 1
    ini = angs[(best[0] + k) % len(angs)] - 2.5; larg = (best[1] - best[0]) * 5.0
    if larg >= 300:
        return 0.0, 360.0
    if larg < A["angulo_minimo_setor"]:
        ini -= (A["angulo_minimo_setor"] - larg) / 2; larg = A["angulo_minimo_setor"]
    return ini % 360, larg


def carimbo(mapa, x, y, R, Q, ini, larg, vento):
    """Soma no mapa a lâmina de UMA posição (perfil triangular – ESTIMATIVA). Devolve o tempo relativo."""
    if vento:   # vento de NE empurra o jato para SW
        ang = math.radians(225); d = L["vento_desloc_frac_raio"] * R
        x, y = x + d * math.cos(ang), y + d * math.sin(ang)
    n = int(math.ceil(R * 1.05)); ci = int(round(x - xs[0])); ri = int(round(y - ys[0]))
    d_ = np.arange(-n, n + 1)
    DX, DY = np.meshgrid(d_ + (ci + xs[0] - x), d_ + (ri + ys[0] - y))
    f = np.clip(1 - np.hypot(DX, DY) / R, 0, None)
    if larg < 359.9:
        f = np.where(((np.degrees(np.arctan2(DY, DX)) % 360 - ini) % 360) <= larg, f, 0.0)
    if f.sum() == 0:
        return 0.0
    t_rel = (math.pi * R ** 2 * larg / 360) / Q        # mesma lâmina média sob cada posição
    sub = f / f.sum() * Q * t_rel
    r0, r1 = max(ri - n, 0), min(ri + n + 1, len(ys)); c0, c1 = max(ci - n, 0), min(ci + n + 1, len(xs))
    if r0 < r1 and c0 < c1:
        mapa[r0:r1, c0:c1] += sub[r0 - (ri - n):r1 - (ri - n), c0 - (ci - n):c1 - (ci - n)]
    return t_rel


# ---------------------------------------------------------------- estado inicial
rf = None
try:
    rf = ler_json("ramais_fixa.json").get("1")
except Exception:
    pass
canhoes = [[p["x"], p["y"]] for p in lay["escolhido"]["canhoes"]]
if rf:
    bomba = list(rf["grupos"][0]["bomba"])
    L75_ini = rf["L75"]
else:
    b = nearest_points(corrego, area)[0]; bomba = [b.x, b.y]; L75_ini = 150.0
ESTADO = dict(canhoes=[c[:] for c in canhoes], bomba=bomba[:])


# ---------------------------------------------------------------- hidráulica da rede
def rede(bomba, canhoes, P_alvo):
    """Árvore mínima bomba+canhões. Começa tudo em 50 mm; enquanto algum canhão fica abaixo de P_alvo,
    troca para 75 mm o primeiro trecho (a partir da bomba) ainda em 50 mm no caminho do PIOR canhão.
    É o critério mais barato: 75 mm só onde a pressão pede."""
    pts = np.array([bomba] + canhoes)
    dm = np.hypot(pts[:, None, 0] - pts[None, :, 0], pts[:, None, 1] - pts[None, :, 1])
    mst = minimum_spanning_tree(dm).toarray(); mst = np.maximum(mst, mst.T)
    _, pred = shortest_path(mst, directed=False, indices=0, return_predecessors=True)
    trechos = {}
    for j in range(1, len(pts)):
        if pred[j] >= 0:
            trechos[j] = dict(i=int(pred[j]), j=j, L=mst[pred[j], j] * FOLGA, L75=0.0)
    caminho = {}
    for j in range(1, len(pts)):
        c, k = [], j
        while k != 0 and k in trechos:
            c.append(k); k = trechos[k]["i"]
        caminho[j] = c[::-1]                     # da bomba para o canhão
    zb = cota(*bomba) - 0.5
    dz = {j: cota(*pts[j]) + A["altura_tubo_subida_m"] - zb for j in caminho}

    def calc(j):
        cam = [(trechos[k]["L"], D75 if trechos[k]["L75"] else D50) for k in caminho[j]]
        return ponto_operacao_manual(K, dz[j], cam or [(1.0, D50)])
    res = {j: calc(j) for j in caminho}
    while res and min(r[2] for r in res.values()) < P_alvo:
        pior = min(res, key=lambda j: res[j][2])
        k = next((k for k in caminho[pior] if not trechos[k]["L75"]), None)
        if k is None:
            break                                 # já é tudo 75 mm: a bomba não dá essa pressão
        trechos[k]["L75"] = trechos[k]["L"]
        res = {j: calc(j) for j in caminho}
    hid = [dict(Q=res[j][0], H=res[j][1], P=res[j][2], R=raio_na_pressao(A, res[j][2])) for j in range(1, len(pts))]
    return pts, list(trechos.values()), hid


def simular(P_alvo, vento):
    pts, trechos, hid = rede(ESTADO["bomba"], ESTADO["canhoes"], P_alvo)
    mapa = np.zeros_like(XX, dtype="float32")
    tempos = []
    for (x, y), h in zip(ESTADO["canhoes"], hid):
        ini, larg = setor(round(x * 2), round(y * 2), round(h["R"] * 2))
        h["ini"], h["larg"] = ini, larg
        tempos.append(carimbo(mapa, x, y, h["R"], h["Q"], ini, larg, vento))
    d = mapa[DENTRO]; me = float(d.mean()) if d.size else 0
    esc = LAMINA / me if me > 0 else 0
    mapa *= esc
    for h, t in zip(hid, tempos):
        h["t_h"] = t * esc / 1000 if esc else 0      # mm·m² / (m³/h) → h
    if me > 0:
        d = mapa[DENTRO]; me2 = d.mean()
        mt = dict(cuc=1 - np.abs(d - me2).mean() / me2, du=np.sort(d)[:len(d) // 4].mean() / me2,
                  seca=(d < 0.5 * me2).mean(), fora=mapa[~DENTRO].sum() / mapa.sum())
    else:
        mt = dict(cuc=0, du=0, seca=1, fora=0)
    return pts, trechos, hid, mapa, mt


def materiais(trechos, n):
    L75 = sum(t["L75"] for t in trechos); L50 = sum(t["L"] for t in trechos) - L75
    b50 = math.ceil(max(0.0, L50 - EXIST_50) / 6); b75 = math.ceil(L75 / 6)
    hid_un = PR["te_50"] + PR["registro_esfera_50"] + PR["adaptador_rosca"]
    itens = [
        ("Cano 50 mm rosca (barra 6 m) a comprar", b50, M["preco_cano_50_rosca_barra"],
         f"usa {min(L50, EXIST_50):.0f} m dos {EXIST_50} m que já existem"),
        ("Cano 75 mm PN40 (barra 6 m)", b75, T["opcoes"]["75"]["preco_pn40"], "saída da bomba"),
        ("Redução 75→50 mm", 1 if b75 else 0, PR["adaptador_rosca"], "ESTIMATIVA"),
        ("Hidrante (tê 50 + registro + adaptador)", n, hid_un, "1 por posição; preços 50 mm ESTIMATIVA"),
        ("Válvula de pé com crivo 2½\"", 1, PR["valvula_pe_crivo"], "Mercado Livre 21/12"),
        ("Manômetro 0-10 bar", 1, PR["manometro"], "ESTIMATIVA"),
        ("Válvula de alívio 2\" (opcional)", 1, PR["valvula_alivio"], "opcional se fechar registro devagar"),
    ]
    return L50, L75, itens


# ---------------------------------------------------------------- interface
# tema escuro, mapa limpo (sem coordenadas), painel de indicadores em "cartões" e lista de compra em tabela
from matplotlib.colors import LinearSegmentedColormap
from matplotlib.patches import FancyBboxPatch

BG, PAINEL, CARTAO, TXT, SUAVE = "#15191e", "#1d2329", "#252c34", "#e8ecef", "#8a96a3"
VERDE, AMARELO, VERMELHO, AZUL, LARANJA = "#4caf7a", "#e6b54a", "#e0605a", "#4aa3df", "#f0a04b"
plt.rcParams.update({"font.family": "DejaVu Sans", "text.color": TXT, "axes.labelcolor": TXT,
                     "xtick.color": SUAVE, "ytick.color": SUAVE, "text.parse_math": False})
CM_AGUA = LinearSegmentedColormap.from_list("agua", ["#d9f2ff", "#7cc4f0", "#2f86d1", "#173f8f", "#0b1f55"])

fig = plt.figure(figsize=(16, 9.2), facecolor=BG)
fig.canvas.manager.set_window_title("Simulador de irrigação – milho")
fig.text(0.015, 0.965, "Simulador de irrigação", fontsize=17, weight="bold", color=TXT)
fig.text(0.015, 0.94, "Milho · canhão Phelps 619 · bomba Buffalo 7 cv · linha fixa com hidrantes",
         fontsize=9.5, color=SUAVE)

ax = fig.add_axes([0.015, 0.13, 0.585, 0.795]); ax.set_facecolor("#0e1114")
for sp in ax.spines.values():
    sp.set_color("#2c343c")
ax.set_xticks([]); ax.set_yticks([])
axp = fig.add_axes([0.615, 0.02, 0.375, 0.955]); axp.set_facecolor(PAINEL); axp.axis("off")
axp.set_xlim(0, 1); axp.set_ylim(0, 1)

# controles
fig.text(0.02, 0.085, "PRESSÃO MÍNIMA NOS CANHÕES  (mais pressão = mais alcance = mais cano 75 mm)", fontsize=8,
         color=SUAVE, weight="bold")
ax_s = fig.add_axes([0.02, 0.045, 0.24, 0.022], facecolor=CARTAO)
s75 = Slider(ax_s, "", 15, 34, valinit=M["pressao_alvo_linha_fixa_mca"], valstep=0.5,
             color=AZUL, track_color="#2c343c", handle_style=dict(facecolor="white", edgecolor=AZUL, size=12))
s75.label.set_color(TXT); s75.label.set_fontsize(9); s75.valtext.set_color(TXT); s75.valtext.set_fontsize(10)
s75.valfmt = "%.1f mca"; s75.valtext.set_text(f"{s75.val:.1f} mca")
ax_chk = fig.add_axes([0.505, 0.012, 0.1, 0.1], facecolor=BG)
chk = CheckButtons(ax_chk, ["Vento NE", "Satélite", "Alcance dos canhões"], [False, True, True],
                   label_props=dict(color=[TXT] * 3, fontsize=[9] * 3),
                   frame_props=dict(edgecolor=[SUAVE] * 3, facecolor=[CARTAO] * 3),
                   check_props=dict(facecolor=[AZUL] * 3))
for sp in ax_chk.spines.values():
    sp.set_visible(False)


def botao(pos, txt, cor):
    b = Button(fig.add_axes(pos), txt, color=cor, hovercolor="#3a4550")
    b.label.set_color(TXT); b.label.set_fontsize(9.5); b.label.set_weight("bold")
    for sp in b.ax.spines.values():
        sp.set_visible(False)
    return b


b_auto = botao([0.315, 0.035, 0.055, 0.042], "Padrão 25", CARTAO)
b_reset = botao([0.375, 0.035, 0.055, 0.042], "Resetar", CARTAO)
b_save = botao([0.435, 0.035, 0.06, 0.042], "Salvar", "#2d6a4f")

# camadas fixas do mapa
sat_img, sat_ext = satelite_utm()
h_sat = ax.imshow(sat_img, origin="lower", extent=sat_ext, zorder=0)
h_lam = ax.imshow(np.full(XX.shape, np.nan), origin="lower", extent=EXT, cmap=CM_AGUA, alpha=.78,
                  vmin=0, vmax=LAMINA * 1.8, zorder=1, interpolation="bilinear")
h_seca = ax.imshow(np.full(XX.shape, np.nan), origin="lower", extent=EXT,
                   cmap=LinearSegmentedColormap.from_list("s", [VERMELHO, VERMELHO]), alpha=.55, vmin=0, vmax=1,
                   zorder=2)
ax.plot(*area.exterior.xy, "-", color="#f5e663", lw=1.8, zorder=3)
ax.plot(*corrego.xy, "-", color="#5fd0ff", lw=3, zorder=3, solid_capstyle="round")
ax.fill(*brejo.exterior.xy, color="#5fd0ff", alpha=.35, zorder=3, lw=0)
ax.set_xlim(EXT[0], EXT[1]); ax.set_ylim(EXT[2], EXT[3]); ax.set_aspect("equal")
# barra de escala e norte
sx, sy = EXT[0] + 12, EXT[2] + 12
ax.plot([sx, sx + 50], [sy, sy], color="white", lw=3, zorder=8, solid_capstyle="butt")
ax.text(sx + 25, sy + 4, "50 m", color="white", ha="center", fontsize=8, zorder=8, weight="bold")
ax.annotate("N", xy=(EXT[1] - 14, EXT[3] - 10), xytext=(EXT[1] - 14, EXT[3] - 34), ha="center", color="white",
            fontsize=10, weight="bold", zorder=8, arrowprops=dict(arrowstyle="-|>", color="white", lw=1.6))
# legenda
from matplotlib.lines import Line2D
leg = [Line2D([], [], color="#f5e663", lw=2, label="Lavoura"),
       Line2D([], [], color="#5fd0ff", lw=3, label="Córrego / brejo"),
       Line2D([], [], color="white", lw=4, label="Cano 75 mm"),
       Line2D([], [], color=LARANJA, lw=2.5, label="Cano 50 mm"),
       Line2D([], [], marker="o", ls="", mfc=VERDE, mec="white", ms=8, label="Canhão (hidrante)"),
       Line2D([], [], marker="s", ls="", mfc=AZUL, mec="white", ms=9, label="Bomba"),
       Line2D([], [], marker="s", ls="", mfc=VERMELHO, mec="none", alpha=.6, ms=9, label="Pouca água (< ½)")]
L_ = ax.legend(handles=leg, loc="upper left", fontsize=8, facecolor="#0e1114", edgecolor="#2c343c",
               labelcolor=TXT, framealpha=.85)
L_.set_zorder(9)
# barra de cores pequena
cax = fig.add_axes([0.44, 0.165, 0.14, 0.008])
cb = fig.colorbar(h_lam, cax=cax, orientation="horizontal")
cb.outline.set_visible(False); cb.ax.tick_params(labelsize=7, colors=SUAVE, length=0)
cax.set_title("água por rega (mm)", fontsize=7.5, color="white", pad=2)
cb.ax.tick_params(colors="white")

dyn, dynp = [], []
SEL = {"tipo": None, "i": None, "art": None}
ULT = {}


def cor_nivel(v, bom, ok, maior_melhor=True):
    if not maior_melhor:
        v, bom, ok = -v, -bom, -ok
    return VERDE if v >= bom else (AMARELO if v >= ok else VERMELHO)


def cartao(x, y, w, h, titulo, valor, sub, cor):
    dynp.append(axp.add_patch(FancyBboxPatch((x, y), w, h, boxstyle="round,pad=0,rounding_size=0.012",
                                             fc=CARTAO, ec="none", transform=axp.transAxes)))
    dynp.append(axp.add_patch(FancyBboxPatch((x, y), 0.008, h, boxstyle="square,pad=0", fc=cor, ec="none")))
    dynp.append(axp.text(x + 0.03, y + h - 0.022, titulo, fontsize=8.5, color=SUAVE, va="top"))
    dynp.append(axp.text(x + 0.03, y + 0.045, valor, fontsize=19, weight="bold", color=TXT, va="center"))
    dynp.append(axp.text(x + 0.03, y + 0.013, sub, fontsize=7.5, color=SUAVE, va="bottom"))


def secao(y, txt):
    dynp.append(axp.text(0.04, y, txt.upper(), fontsize=8.5, weight="bold", color=SUAVE, va="top"))
    dynp.append(axp.plot([0.04, 0.96], [y - 0.022, y - 0.022], color="#2c343c", lw=1)[0])


def desenhar(*_):
    for a in dyn + dynp:
        a.remove()
    dyn.clear(); dynp.clear()
    vento, sat_on, raios = chk.get_status()
    h_sat.set_visible(sat_on)
    s75.valtext.set_text(f"{s75.val:.1f} mca")
    pts, trechos, hid, mapa, mt = simular(s75.val, vento)
    h_lam.set_data(np.where(mapa > 0.3, mapa, np.nan))
    h_seca.set_data(np.where(DENTRO & (mapa < 0.5 * LAMINA), 1.0, np.nan))
    for t in trechos:
        (xa, ya), (xb, yb) = pts[t["i"]], pts[t["j"]]
        f = t["L75"] / t["L"] if t["L"] else 0
        xm, ym = xa + f * (xb - xa), ya + f * (yb - ya)
        if f > 0:
            dyn.extend(ax.plot([xa, xm], [ya, ym], "-", color="white", lw=4, zorder=4, solid_capstyle="round"))
        if f < 1:
            dyn.extend(ax.plot([xm, xb], [ym, yb], "-", color=LARANJA, lw=2.5, zorder=4, solid_capstyle="round"))
    for k, ((x, y), h) in enumerate(zip(ESTADO["canhoes"], hid)):
        cor = cor_nivel(h["P"], 25, M["pressao_minima_aceita_mca"])
        if raios:
            th = np.radians(np.linspace(h["ini"], h["ini"] + h["larg"], 72))
            xx = x + h["R"] * np.cos(th); yy = y + h["R"] * np.sin(th)
            if h["larg"] < 359.9:
                xx = np.r_[x, xx, x]; yy = np.r_[y, yy, y]
            dyn.extend(ax.plot(xx, yy, "-", color="white", lw=.6, alpha=.45, zorder=5))
        dyn.extend(ax.plot(x, y, "o", color=cor, mec="white", mew=1.5, ms=11, zorder=6))
        dyn.append(ax.text(x, y, str(k + 1), ha="center", va="center", fontsize=6.5, weight="bold",
                           color="white", zorder=7))
        dyn.append(ax.annotate(f"{h['P']:.0f} mca · {h['R']:.0f} m · {h['t_h']:.1f} h", (x, y), xytext=(0, -13),
                               textcoords="offset points", ha="center", fontsize=6.3, color="white", zorder=7,
                               bbox=dict(boxstyle="round,pad=0.25", fc="#0e1114", ec="none", alpha=.7)))
    dyn.extend(ax.plot(*ESTADO["bomba"], "s", color=AZUL, mec="white", mew=1.5, ms=13, zorder=6))
    dyn.append(ax.annotate("BOMBA", ESTADO["bomba"], xytext=(0, 11), textcoords="offset points", ha="center",
                           fontsize=7.5, weight="bold", color="white", zorder=7,
                           bbox=dict(boxstyle="round,pad=0.25", fc=AZUL, ec="none")))

    # ---------------- painel
    n = len(ESTADO["canhoes"]); horas = sum(h["t_h"] for h in hid)
    L50, L75, itens = materiais(trechos, n)
    total = sum(q * p for _, q, p, _ in itens); total_sem = total - PR["valvula_alivio"]
    Pmin = min((h["P"] for h in hid), default=0)
    pior = max(hid, key=lambda h: h["Q"] * h["H"]) if hid else dict(Q=0, H=0)
    kw = 9.81 * pior["Q"] / 3600 * pior["H"] / CFG["bomba"]["rendimento"]["base"]
    gas = sum(9.81 * h["Q"] / 3600 * h["H"] / CFG["bomba"]["rendimento"]["base"] * h["t_h"] for h in hid) \
        * sum(CFG["bomba"]["consumo_L_kWh"].values()) / 2

    dynp.append(axp.text(0.04, 0.975, f"Rega a cada {TR} dias  ·  {LAMINA:.0f} mm por rega  ·  "
                         f"{'com vento NE' if vento else 'sem vento'}", fontsize=9.5, color=TXT, va="top"))
    secao(0.94, "Qualidade da rega")
    W, H_, G_ = 0.29, 0.10, 0.025
    y1 = 0.79
    cartao(0.04, y1, W, H_, "Uniformidade (CUC)", f"{mt['cuc']*100:.0f} %", "bom ≥ 80 %", cor_nivel(mt["cuc"], .8, .7))
    cartao(0.04 + W + G_, y1, W, H_, "Área com pouca água", f"{mt['seca']*100:.1f} %", "menos de ½ da média",
           cor_nivel(mt["seca"], .05, .12, False))
    cartao(0.04 + 2 * (W + G_), y1, W, H_, "Água fora da lavoura", f"{mt['fora']*100:.0f} %", "perdida",
           cor_nivel(mt["fora"], .05, .1, False))
    secao(0.765, "Trabalho e bomba")
    y2 = 0.615
    cartao(0.04, y2, W, H_, "Trocas de canhão", f"{n/TR:.1f} /dia", f"{n} posições por rega", cor_nivel(n / TR, 1.5, 2.5, False))
    cartao(0.04 + W + G_, y2, W, H_, "Bomba ligada", f"{horas/TR:.1f} h/dia", f"{horas:.0f} h por rega",
           cor_nivel(horas / TR, 6, 9, False))
    cartao(0.04 + 2 * (W + G_), y2, W, H_, "Gasolina", f"{gas:.0f} L", "por rega (estimativa)", AZUL)
    ok_motor = kw <= 4.0
    dynp.append(axp.text(0.04, 0.595, f"Pressão mínima nos canhões {Pmin:.1f} mca   ·   ponto mais pesado: "
                         f"{pior['Q']:.1f} m³/h a {pior['H']:.0f} mca → {kw:.1f} kW no eixo",
                         fontsize=8, color=SUAVE, va="top"))
    dynp.append(axp.text(0.04, 0.568, ("✔ dentro do que o motor 7 cv entrega (~4,0 kW)" if ok_motor else
                                       "⚠ acima dos ~4,0 kW do motor 7 cv – estrangular o registro nesse ponto"),
                         fontsize=8, color=VERDE if ok_motor else AMARELO, va="top", weight="bold"))

    secao(0.53, "Lista de compra")
    y = 0.485
    dynp.append(axp.text(0.06, y, "Qtd", fontsize=8, color=SUAVE)); dynp.append(axp.text(0.15, y, "Item", fontsize=8, color=SUAVE))
    dynp.append(axp.text(0.95, y, "R$", fontsize=8, color=SUAVE, ha="right"))
    y -= 0.032
    for nome, q, p, obs in itens:
        if not q:
            continue
        opc = "opcional" in nome
        c = SUAVE if opc else TXT
        dynp.append(axp.text(0.06, y, f"{q}", fontsize=9, color=c, weight="bold"))
        dynp.append(axp.text(0.15, y, nome.replace(" (opcional)", ""), fontsize=8.8, color=c))
        dynp.append(axp.text(0.15, y - 0.019, obs, fontsize=7, color=SUAVE))
        dynp.append(axp.text(0.95, y, f"{q*p:,.0f}".replace(",", "."), fontsize=9, color=c, ha="right"))
        y -= 0.043
    dynp.append(axp.plot([0.04, 0.96], [y + 0.02, y + 0.02], color="#2c343c", lw=1)[0])
    dynp.append(axp.text(0.06, y - 0.005, "TOTAL", fontsize=10, weight="bold", color=TXT))
    dynp.append(axp.text(0.95, y - 0.005, f"R$ {total_sem:,.0f}".replace(",", "."), fontsize=15, weight="bold",
                         color=VERDE, ha="right"))
    dynp.append(axp.text(0.95, y - 0.035, f"com válvula de alívio: R$ {total:,.0f}".replace(",", "."),
                         fontsize=7.5, color=SUAVE, ha="right"))
    dynp.append(axp.text(0.06, y - 0.035, f"Cano: 50 mm {L50:.0f} m · 75 mm {L75:.0f} m", fontsize=7.5, color=SUAVE))

    secao(0.1, "Já temos")
    dynp.append(axp.text(0.06, 0.062, f"Canhão Phelps (~R$ 400)  ·  Bomba Buffalo (R$ 1.900)  ·  "
                         f"{EXIST_50} m de cano 50 mm (R$ 1.400)", fontsize=8, color=TXT, va="top"))
    dynp.append(axp.text(0.06, 0.03, "Arraste canhões e bomba  ·  botão direito: põe / tira canhão",
                         fontsize=7.5, color=SUAVE, va="top", style="italic"))
    ULT.update(pts=pts, trechos=trechos, hid=hid, mt=mt, itens=itens, L50=L50, L75=L75, horas=horas)
    fig.canvas.draw_idle()


def perto(ev):
    if ev.xdata is None:
        return None, None
    tol = (ax.get_xlim()[1] - ax.get_xlim()[0]) / 70
    if math.dist((ev.xdata, ev.ydata), ESTADO["bomba"]) < tol:
        return "bomba", None
    for i, c in enumerate(ESTADO["canhoes"]):
        if math.dist((ev.xdata, ev.ydata), c) < tol:
            return "canhao", i
    return None, None


def on_press(ev):
    if ev.inaxes is not ax or (fig.canvas.toolbar and fig.canvas.toolbar.mode):
        return
    tipo, i = perto(ev)
    if ev.button == 3:
        if tipo == "canhao":
            ESTADO["canhoes"].pop(i)
        elif tipo is None:
            ESTADO["canhoes"].append([ev.xdata, ev.ydata])
        desenhar(); return
    if tipo:
        art, = ax.plot(*(ESTADO["bomba"] if tipo == "bomba" else ESTADO["canhoes"][i]), "o", ms=16, mfc="none",
                       mec="white", mew=2, zorder=10)
        SEL.update(tipo=tipo, i=i, art=art)


def on_move(ev):
    """Durante o arraste só move o marcador (rápido); recalcula tudo ao soltar."""
    if SEL["tipo"] is None or ev.inaxes is not ax or ev.xdata is None:
        return
    if SEL["tipo"] == "bomba":
        p = nearest_points(margem, Point(ev.xdata, ev.ydata))[0]; xy = [p.x, p.y]; ESTADO["bomba"] = xy
    else:
        xy = [ev.xdata, ev.ydata]; ESTADO["canhoes"][SEL["i"]] = xy
    SEL["art"].set_data([xy[0]], [xy[1]]); fig.canvas.draw_idle()


def on_release(ev):
    if SEL["art"] is not None:
        SEL["art"].remove(); SEL.update(tipo=None, i=None, art=None); desenhar()


def auto75(_):
    s75.set_val(M["pressao_alvo_linha_fixa_mca"])


def reset(_):
    ESTADO["canhoes"] = [c[:] for c in canhoes]; ESTADO["bomba"] = bomba[:]
    s75.set_val(M["pressao_alvo_linha_fixa_mca"]); desenhar()


def salvar(_):
    SAIDAS.mkdir(exist_ok=True)
    with open(SAIDAS / "simulador_materiais.csv", "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f); w.writerow(["item", "quantidade", "preco_unit_R$", "total_R$", "obs"])
        for nome, q, p, obs in ULT["itens"]:
            w.writerow([nome, q, f"{p:.2f}", f"{q*p:.2f}", obs])
    out = dict(bomba=ESTADO["bomba"], P_alvo_mca=s75.val,
               canhoes=[dict(x=c[0], y=c[1], P=h["P"], Q=h["Q"], R=h["R"], setor_ini=h["ini"],
                             setor_larg=h["larg"], t_h=h["t_h"]) for c, h in zip(ESTADO["canhoes"], ULT["hid"])],
               trechos=[dict(de=list(ULT["pts"][t["i"]]), para=list(ULT["pts"][t["j"]]), L=t["L"], L_75mm=t["L75"])
                        for t in ULT["trechos"]],
               metricas={k: float(v) for k, v in ULT["mt"].items()}, horas_por_rega=ULT["horas"])
    (SAIDAS / "simulador_layout.json").write_text(json.dumps(out, indent=1, ensure_ascii=False), encoding="utf-8")
    fig.savefig(SAIDAS / "simulador_print.png", dpi=130, facecolor=BG)
    print("salvo: saidas/simulador_layout.json, simulador_materiais.csv, simulador_print.png")


s75.on_changed(desenhar); chk.on_clicked(desenhar)
b_auto.on_clicked(auto75); b_reset.on_clicked(reset); b_save.on_clicked(salvar)
fig.canvas.mpl_connect("button_press_event", on_press)
fig.canvas.mpl_connect("motion_notify_event", on_move)
fig.canvas.mpl_connect("button_release_event", on_release)
desenhar()
if __name__ == "__main__":
    import sys
    if "--teste" in sys.argv:          # gera a imagem sem abrir janela (para conferir)
        salvar(None)
    else:
        plt.show()
