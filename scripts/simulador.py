"""SIMULADOR DE IRRIGAÇÃO – programa de janela (Tkinter + mapa matplotlib), roda offline.

    .venv/bin/python scripts/simulador.py            # abre a janela
    .venv/bin/python scripts/simulador.py --teste    # só gera saidas/simulador_print.png (conferência)

Janela:
  ESQUERDA  – projeto (novo do zero / abrir / salvar / salvar como), LISTA NUMERADA dos canhões já
              posicionados (ordem = ordem da rega; ↑ ↓ muda a ordem) e o EDITOR do canhão selecionado:
              modelo (dimensionamento), setor automático ou manual, "travado" e o MOTIVO da posição
              (o motivo e a trava ficam salvos para a otimização respeitar depois).
  CENTRO    – mapa sobre o satélite: lâmina, áreas com pouca água, canos (75 mm branco / 50 mm laranja).
              Arrastar canhão ou bomba; clique no vazio põe canhão (modo "Adicionar"); botão direito
              num canhão tira. Durante o arraste só o canhão é redesenhado (rápido); as contas são
              refeitas ao soltar.
  DIREITA   – pressão mínima alvo, vento/satélite/alcance, modo de operação (1 canhão de cada modelo
              móvel ou 1 canhão fixo por posição), indicadores e lista de compra.
  "Catálogo" – cadastra/edita modelos de canhão (vazão, pressão, raio, preço, quantos já tem).

Contas (iguais às do relatório): rede = árvore mínima bomba→hidrantes; 75 mm só no caminho dos canhões
que ficariam abaixo da pressão alvo; ponto de operação por Hazen-Williams + curva da bomba (ESTIMATIVA);
raio ∝ P^0,3 (ESTIMATIVA); perfil triangular (ESTIMATIVA); cada posição rega o tempo que dá a mesma
lâmina média sob ela. Projetos ficam em dados/projetos/*.json; o projeto atual (13 posições) é salvo
lá como "atual_13_posicoes.json" e é protegido (Salvar pede outro nome).
"""
import copy
import csv
import json
import math
import sys
import tkinter as tk
from functools import lru_cache
from pathlib import Path
from tkinter import filedialog, messagebox, simpledialog, ttk

import geopandas as gpd
import matplotlib
matplotlib.use("TkAgg")
import numpy as np
import rasterio
import shapely
from matplotlib.backends.backend_tkagg import FigureCanvasTkAgg, NavigationToolbar2Tk
from matplotlib.colors import LinearSegmentedColormap
from matplotlib.figure import Figure
from matplotlib.lines import Line2D
from PIL import Image
from pyproj import Transformer
from scipy.sparse.csgraph import minimum_spanning_tree, shortest_path
from shapely.geometry import Point
from shapely.ops import nearest_points

from comum import CFG, DADOS, EPSG, SAIDAS, ler_json, ponto_operacao_manual

A, T, M, L, PR = CFG["aspersor_A"], CFG["tubos"], CFG["movel"], CFG["layout"], CFG["precos"]
D50, D75 = T["opcoes"]["50"]["d_int_mm"], T["opcoes"]["75"]["d_int_mm"]
FOLGA = T["folga_desenho"]
EXIST_50 = M["cano_50_existente_m"]
EXP_R = A.get("expoente_raio_pressao", 0.3)
SUBIDA = A["altura_tubo_subida_m"]
PROJ_DIR = DADOS / "projetos"; PROJ_DIR.mkdir(exist_ok=True)

G = DADOS / "geometria.gpkg"
area = gpd.read_file(G, layer="area").geometry[0]
corrego = gpd.read_file(G, layer="corrego").geometry[0]
brejo = gpd.read_file(G, layer="brejo_area").geometry[0]
margem = shapely.union(corrego, brejo.exterior)
dem = rasterio.open(DADOS / "dem_utm.tif")
demanda = ler_json("demanda.json")

EF = sum(CFG["irrigacao"]["eficiencia"].values()) / 2
TR = demanda["turno_rega_dias"]["base"]
LAMINA = TR * demanda["etc_projeto_mm_dia"] / EF          # mm brutos por rega

x0, y0, x1, y1 = area.bounds
MARG = 40
xs = np.arange(x0 - MARG, x1 + MARG, 1.0) + 0.5
ys = np.arange(y0 - MARG, y1 + MARG, 1.0) + 0.5
XX, YY = np.meshgrid(xs, ys)
DENTRO = shapely.contains_xy(area, XX, YY)
EXT = (xs[0] - .5, xs[-1] + .5, ys[0] - .5, ys[-1] + .5)


@lru_cache(maxsize=65536)
def cota(xr, yr):
    return float(next(dem.sample([(xr, yr)]))[0])


def z(x, y):
    return cota(round(x, 0), round(y, 0))


# ================================================================ cálculos
def satelite_utm():
    cache = DADOS / "satelite_utm.npz"
    if cache.exists():
        d = np.load(cache); return d["img"], tuple(d["ext"])
    s = ler_json("satelite.json")
    img = np.asarray(Image.open(DADOS / s["arquivo"]).convert("RGB"))
    to_m = Transformer.from_crs(4326, 3857, always_xy=True)
    to_merc = Transformer.from_crs(EPSG, 3857, always_xy=True)
    mx0, my1 = to_m.transform(s["oeste"], s["norte"]); mx1, my0 = to_m.transform(s["leste"], s["sul"])
    GX, GY = np.meshgrid(np.arange(EXT[0], EXT[1], 0.5), np.arange(EXT[2], EXT[3], 0.5))
    MX, MY = to_merc.transform(GX, GY)
    c = ((MX - mx0) / (mx1 - mx0) * img.shape[1]).astype(int)
    r = ((my1 - MY) / (my1 - my0) * img.shape[0]).astype(int)
    ok = (c >= 0) & (c < img.shape[1]) & (r >= 0) & (r < img.shape[0])
    out = np.full(GX.shape + (3,), 200, dtype=np.uint8); out[ok] = img[r[ok], c[ok]]
    np.savez_compressed(cache, img=out, ext=np.array(EXT))
    return out, EXT


@lru_cache(maxsize=65536)
def setor_auto(xr, yr, Rr, angmin):
    """Maior arco de direções ≥70 % dentro da lavoura (mín. angmin°). Devolve (início°, largura°)."""
    if angmin >= 360:
        return 0.0, 360.0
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
    if larg < angmin:
        ini -= (angmin - larg) / 2; larg = angmin
    return ini % 360, larg


def carimbo(mapa, x, y, R, Q, ini, larg, vento):
    """Soma no mapa a lâmina de UMA posição (perfil triangular). Devolve o tempo relativo."""
    if vento:   # vento de NE empurra o jato para SW
        d = L["vento_desloc_frac_raio"] * R
        x, y = x + d * math.cos(math.radians(225)), y + d * math.sin(math.radians(225))
    n = int(math.ceil(R * 1.05)); ci = int(round(x - xs[0])); ri = int(round(y - ys[0]))
    d_ = np.arange(-n, n + 1)
    DX, DY = np.meshgrid(d_ + (ci + xs[0] - x), d_ + (ri + ys[0] - y))
    f = np.clip(1 - np.hypot(DX, DY) / R, 0, None)
    if larg < 359.9:
        f = np.where(((np.degrees(np.arctan2(DY, DX)) % 360 - ini) % 360) <= larg, f, 0.0)
    if f.sum() == 0:
        return 0.0
    t_rel = (math.pi * R ** 2 * larg / 360) / Q
    sub = f / f.sum() * Q * t_rel
    r0, r1 = max(ri - n, 0), min(ri + n + 1, len(ys)); c0, c1 = max(ci - n, 0), min(ci + n + 1, len(xs))
    if r0 < r1 and c0 < c1:
        mapa[r0:r1, c0:c1] += sub[r0 - (ri - n):r1 - (ri - n), c0 - (ci - n):c1 - (ci - n)]
    return t_rel


def rede(bomba, canhoes, catalogo, P_alvo):
    """Árvore mínima bomba+canhões; tudo 50 mm e troca para 75 mm o 1º trecho em 50 mm no caminho do
    canhão com menor pressão, até todos ≥ P_alvo (75 mm só onde a pressão pede)."""
    if not canhoes:
        return np.array([bomba]), [], []
    pts = np.array([bomba] + [[c["x"], c["y"]] for c in canhoes])
    dm = np.hypot(pts[:, None, 0] - pts[None, :, 0], pts[:, None, 1] - pts[None, :, 1])
    mst = minimum_spanning_tree(dm).toarray(); mst = np.maximum(mst, mst.T)
    _, pred = shortest_path(mst, directed=False, indices=0, return_predecessors=True)
    tre = {j: dict(i=int(pred[j]), j=j, L=mst[pred[j], j] * FOLGA, L75=0.0)
           for j in range(1, len(pts)) if pred[j] >= 0}
    cam = {}
    for j in range(1, len(pts)):
        c, k = [], j
        while k != 0 and k in tre:
            c.append(k); k = tre[k]["i"]
        cam[j] = c[::-1]
    zb = z(*bomba) - 0.5
    mod = {j: catalogo[canhoes[j - 1]["modelo"]] for j in cam}
    Kj = {j: mod[j]["vazao_m3h"] / math.sqrt(mod[j]["pressao_nominal_mca"]) for j in cam}
    dz = {j: z(*pts[j]) + SUBIDA - zb for j in cam}

    def calc(j):
        tr = [(tre[k]["L"], D75 if tre[k]["L75"] else D50) for k in cam[j]]
        return ponto_operacao_manual(Kj[j], dz[j], tr or [(1.0, D50)])
    res = {j: calc(j) for j in cam}
    while min(r[2] for r in res.values()) < P_alvo:
        pior = min(res, key=lambda j: res[j][2])
        k = next((k for k in cam[pior] if not tre[k]["L75"]), None)
        if k is None:
            break
        tre[k]["L75"] = tre[k]["L"]
        res.update({j: calc(j) for j in cam if k in cam[j]})
    hid = []
    for j in range(1, len(pts)):
        Q, H, P, _ = res[j]; m = mod[j]
        hid.append(dict(Q=Q, H=H, P=P, R=m["raio_m"] * (max(P, 1e-3) / m["pressao_nominal_mca"]) ** EXP_R))
    return pts, list(tre.values()), hid


def simular(proj, vento):
    cat = {m["nome"]: m for m in proj["catalogo"]}
    pts, tre, hid = rede(proj["bomba"], proj["canhoes"], cat, proj["P_alvo"])
    mapa = np.zeros_like(XX, dtype="float32"); tempos = []
    for c, h in zip(proj["canhoes"], hid):
        m = cat[c["modelo"]]
        if c.get("setor_auto", True):
            ini, larg = setor_auto(round(c["x"] * 2), round(c["y"] * 2), round(h["R"] * 2), m.get("angulo_min", 180))
        else:
            ini, larg = c.get("ini", 0.0), c.get("larg", 360.0)
        h["ini"], h["larg"] = ini, larg
        tempos.append(carimbo(mapa, c["x"], c["y"], h["R"], h["Q"], ini, larg, vento))
    d = mapa[DENTRO]; me = float(d.mean()) if d.size else 0.0
    esc = LAMINA / me if me > 0 else 0.0
    mapa *= esc
    for h, t in zip(hid, tempos):
        h["t_h"] = t * esc / 1000 if esc else 0.0
    if me > 0:
        d = mapa[DENTRO]; me2 = d.mean()
        mt = dict(cuc=1 - np.abs(d - me2).mean() / me2, du=np.sort(d)[:len(d) // 4].mean() / me2,
                  seca=(d < 0.5 * me2).mean(), fora=mapa[~DENTRO].sum() / mapa.sum())
    else:
        mt = dict(cuc=0.0, du=0.0, seca=1.0, fora=0.0)
    return pts, tre, hid, mapa, mt


def materiais(proj, tre):
    cat = {m["nome"]: m for m in proj["catalogo"]}
    L75 = sum(t["L75"] for t in tre); L50 = sum(t["L"] for t in tre) - L75
    b50 = math.ceil(max(0.0, L50 - EXIST_50) / 6); b75 = math.ceil(L75 / 6)
    n = len(proj["canhoes"])
    itens, usados = [], {}
    for c in proj["canhoes"]:
        usados[c["modelo"]] = usados.get(c["modelo"], 0) + 1
    for nome, q in usados.items():
        precisa = q if proj["fixo_por_posicao"] else 1
        comprar = max(0, precisa - int(cat[nome].get("ja_tem", 0)))
        if comprar:
            itens.append((f"Canhão {nome}", comprar, cat[nome]["preco"], cat[nome].get("fonte", "")))
    if proj["fixo_por_posicao"] and n > 1:
        itens.append(("Tripé para canhão", n - 1, PR["tripe_canhao"], "1 por posição (1 já existe – A CONFIRMAR)"))
    itens += [
        ("Cano 50 mm rosca (barra 6 m)", b50, M["preco_cano_50_rosca_barra"], f"usa os {EXIST_50} m que já existem"),
        ("Cano 75 mm PN40 (barra 6 m)", b75, T["opcoes"]["75"]["preco_pn40"], "só onde a pressão pede"),
        ("Redução 75→50 mm", 1 if b75 else 0, PR["adaptador_rosca"], "ESTIMATIVA"),
        ("Hidrante (tê 50 + registro + adaptador)", n, PR["te_50"] + PR["registro_esfera_50"] + PR["adaptador_rosca"],
         "1 por posição · ESTIMATIVA"),
        ("Válvula de pé com crivo 2½\"", 1 if n else 0, PR["valvula_pe_crivo"], "Mercado Livre 21/12"),
        ("Manômetro 0-10 bar", 1 if n else 0, PR["manometro"], "ESTIMATIVA"),
        ("Válvula de alívio 2\" (opcional)", 1 if n else 0, PR["valvula_alivio"], "opcional se fechar registro devagar"),
    ]
    return L50, L75, [i for i in itens if i[1]]


# ================================================================ projetos
def catalogo_padrao():
    return copy.deepcopy(CFG["catalogo_canhoes"])


def projeto_atual():
    lay = ler_json("layout.json")
    try:
        bomba = list(ler_json("ramais_fixa.json")["1"]["grupos"][0]["bomba"])
    except Exception:
        b = nearest_points(corrego, area)[0]; bomba = [b.x, b.y]
    cat = catalogo_padrao()
    return dict(nome="Atual – 13 posições (Phelps 619)", protegido=True, bomba=bomba,
                P_alvo=M["pressao_alvo_linha_fixa_mca"], fixo_por_posicao=False, catalogo=cat,
                canhoes=[dict(x=p["x"], y=p["y"], modelo=cat[0]["nome"], setor_auto=True, ini=p["setor_ini"],
                              larg=p["setor_larg"], travado=False, motivo="") for p in lay["escolhido"]["canhoes"]])


ARQ_ATUAL = PROJ_DIR / "atual_13_posicoes.json"
if not ARQ_ATUAL.exists():
    ARQ_ATUAL.write_text(json.dumps(projeto_atual(), indent=1, ensure_ascii=False), encoding="utf-8")


def abrir_projeto(arq):
    p = json.loads(Path(arq).read_text(encoding="utf-8"))
    p.setdefault("catalogo", catalogo_padrao()); p.setdefault("fixo_por_posicao", False)
    p.setdefault("P_alvo", M["pressao_alvo_linha_fixa_mca"])
    return p


# ================================================================ interface
BG, PAINEL, CARTAO, TXT, SUAVE = "#15191e", "#1d2329", "#252c34", "#e8ecef", "#8a96a3"
VERDE, AMARELO, VERMELHO, AZUL, LARANJA = "#4caf7a", "#e6b54a", "#e0605a", "#4aa3df", "#f0a04b"
CM_AGUA = LinearSegmentedColormap.from_list("agua", ["#d9f2ff", "#7cc4f0", "#2f86d1", "#173f8f", "#0b1f55"])


def nivel(v, bom, ok, maior_melhor=True):
    if not maior_melhor:
        v, bom, ok = -v, -bom, -ok
    return VERDE if v >= bom else (AMARELO if v >= ok else VERMELHO)


def brl(v):
    return f"R$ {v:,.0f}".replace(",", ".")


class App:
    def __init__(self, root, arq=ARQ_ATUAL):
        self.root = root
        self.arq = Path(arq)
        self.proj = abrir_projeto(arq)
        self.sel = None
        self.drag = None
        self.ult = {}
        self.fundo = None
        self._estilo()
        root.title("Simulador de irrigação – milho")
        root.configure(bg=BG); root.geometry("1680x960")
        self.v_vento = tk.BooleanVar(value=False); self.v_sat = tk.BooleanVar(value=True)
        self.v_raio = tk.BooleanVar(value=True); self.v_add = tk.BooleanVar(value=False)
        self.v_fixo = tk.BooleanVar(value=self.proj["fixo_por_posicao"])
        self.v_palvo = tk.DoubleVar(value=self.proj["P_alvo"])
        self.v_modelo_novo = tk.StringVar(value=self.proj["catalogo"][0]["nome"])
        self._esquerda(); self._direita(); self._mapa()
        self.recalcular()

    # ---------------------------------------------------------------- estilo
    def _estilo(self):
        s = ttk.Style(self.root); s.theme_use("clam")
        s.configure(".", background=PAINEL, foreground=TXT, fieldbackground=CARTAO, bordercolor="#2c343c",
                    font=("DejaVu Sans", 10))
        s.configure("TFrame", background=PAINEL)
        s.configure("TLabel", background=PAINEL, foreground=TXT)
        s.configure("Sub.TLabel", foreground=SUAVE, font=("DejaVu Sans", 8))
        s.configure("Sec.TLabel", foreground=SUAVE, font=("DejaVu Sans", 9, "bold"))
        s.configure("Tit.TLabel", font=("DejaVu Sans", 15, "bold"))
        s.configure("TButton", background=CARTAO, foreground=TXT, borderwidth=0, padding=(8, 5))
        s.map("TButton", background=[("active", "#3a4550")])
        s.configure("Verde.TButton", background="#2d6a4f"); s.map("Verde.TButton", background=[("active", "#3c8a67")])
        s.configure("Verm.TButton", background="#7a2e2b"); s.map("Verm.TButton", background=[("active", "#9a3e3a")])
        s.configure("TCheckbutton", background=PAINEL, foreground=TXT)
        s.map("TCheckbutton", background=[("active", PAINEL)], indicatorcolor=[("selected", AZUL), ("!selected", CARTAO)])
        s.configure("TRadiobutton", background=PAINEL, foreground=TXT)
        s.map("TRadiobutton", background=[("active", PAINEL)], indicatorcolor=[("selected", AZUL), ("!selected", CARTAO)])
        s.configure("Treeview", background=CARTAO, fieldbackground=CARTAO, foreground=TXT, rowheight=24, borderwidth=0)
        s.configure("Treeview.Heading", background=PAINEL, foreground=SUAVE, font=("DejaVu Sans", 8, "bold"))
        s.map("Treeview", background=[("selected", "#2f5d86")])
        s.configure("TCombobox", fieldbackground=CARTAO, background=CARTAO, foreground=TXT, arrowcolor=TXT)
        s.map("TCombobox", fieldbackground=[("readonly", CARTAO)], foreground=[("readonly", TXT)])
        s.configure("TEntry", fieldbackground=CARTAO, foreground=TXT, insertcolor=TXT)
        s.configure("TSpinbox", fieldbackground=CARTAO, foreground=TXT, arrowcolor=TXT, insertcolor=TXT)
        s.configure("Horizontal.TScale", background=PAINEL, troughcolor=CARTAO)
        self.root.option_add("*TCombobox*Listbox.background", CARTAO)
        self.root.option_add("*TCombobox*Listbox.foreground", TXT)

    def secao(self, pai, txt):
        ttk.Label(pai, text=txt.upper(), style="Sec.TLabel").pack(anchor="w", pady=(12, 2))
        tk.Frame(pai, height=1, bg="#2c343c").pack(fill="x", pady=(0, 6))

    # ---------------------------------------------------------------- painel esquerdo
    def _esquerda(self):
        f = ttk.Frame(self.root, padding=12, width=380); f.pack(side="left", fill="y"); f.pack_propagate(False)
        ttk.Label(f, text="Simulador de irrigação", style="Tit.TLabel").pack(anchor="w")
        self.l_proj = ttk.Label(f, text="", style="Sub.TLabel"); self.l_proj.pack(anchor="w")
        lb = ttk.Frame(f); lb.pack(fill="x", pady=(8, 0))
        for txt, cmd in (("Novo do zero", self.novo), ("Abrir…", self.abrir), ("Salvar", self.salvar),
                         ("Salvar como", self.salvar_como)):
            ttk.Button(lb, text=txt, command=cmd).pack(side="left", padx=(0, 3), expand=True, fill="x")

        self.secao(f, "Canhões posicionados (ordem da rega)")
        tv = ttk.Frame(f); tv.pack(fill="both", expand=True)
        cols = ("n", "modelo", "P", "R", "h", "t")
        self.tree = ttk.Treeview(tv, columns=cols, show="headings", selectmode="browse", height=12)
        for c, t_, w in zip(cols, ("#", "Modelo", "mca", "raio", "horas", "trava"), (32, 140, 44, 44, 46, 40)):
            self.tree.heading(c, text=t_); self.tree.column(c, width=w, anchor="w" if c == "modelo" else "center")
        sb = ttk.Scrollbar(tv, orient="vertical", command=self.tree.yview); self.tree.configure(yscrollcommand=sb.set)
        self.tree.pack(side="left", fill="both", expand=True); sb.pack(side="right", fill="y")
        self.tree.bind("<<TreeviewSelect>>", self._sel_lista)
        for tg, cor in (("verde", VERDE), ("amarelo", AMARELO), ("vermelho", VERMELHO)):
            self.tree.tag_configure(tg, foreground=cor)
        lb2 = ttk.Frame(f); lb2.pack(fill="x", pady=4)
        ttk.Button(lb2, text="Subir", width=6, command=lambda: self.mover_ordem(-1)).pack(side="left")
        ttk.Button(lb2, text="Descer", width=7, command=lambda: self.mover_ordem(1)).pack(side="left", padx=4)
        ttk.Button(lb2, text="Remover", style="Verm.TButton", command=self.remover).pack(side="left")
        ttk.Checkbutton(lb2, text="Adicionar ao clicar", variable=self.v_add).pack(side="right")
        lm = ttk.Frame(f); lm.pack(fill="x")
        ttk.Label(lm, text="Modelo p/ novos:", style="Sub.TLabel").pack(side="left")
        self.cb_novo = ttk.Combobox(lm, textvariable=self.v_modelo_novo, state="readonly", width=30)
        self.cb_novo.pack(side="left", padx=4)

        self.secao(f, "Canhão selecionado")
        ed = ttk.Frame(f); ed.pack(fill="x")
        self.l_sel = ttk.Label(ed, text="", style="Sub.TLabel")
        self.l_sel.grid(row=0, column=0, columnspan=4, sticky="w")
        ttk.Label(ed, text="Modelo").grid(row=1, column=0, sticky="w", pady=3)
        self.v_mod = tk.StringVar()
        self.cb_mod = ttk.Combobox(ed, textvariable=self.v_mod, state="readonly", width=32)
        self.cb_mod.grid(row=1, column=1, columnspan=3, sticky="we")
        self.cb_mod.bind("<<ComboboxSelected>>", lambda e: self.aplicar_editor())
        self.v_sauto = tk.BooleanVar(value=True)
        ttk.Checkbutton(ed, text="Setor automático (gira só sobre a lavoura)", variable=self.v_sauto,
                        command=self.aplicar_editor).grid(row=2, column=0, columnspan=4, sticky="w")
        ttk.Label(ed, text="início°").grid(row=3, column=0, sticky="w")
        self.v_ini = tk.DoubleVar(value=0); self.v_larg = tk.DoubleVar(value=360)
        self.sp_ini = ttk.Spinbox(ed, from_=0, to=355, increment=5, width=6, textvariable=self.v_ini,
                                  command=self.aplicar_editor)
        self.sp_ini.grid(row=3, column=1, sticky="w")
        ttk.Label(ed, text="abertura°").grid(row=3, column=2, sticky="e")
        self.sp_larg = ttk.Spinbox(ed, from_=30, to=360, increment=5, width=6, textvariable=self.v_larg,
                                   command=self.aplicar_editor)
        self.sp_larg.grid(row=3, column=3, sticky="w")
        for sp in (self.sp_ini, self.sp_larg):
            sp.bind("<Return>", lambda e: self.aplicar_editor())
        self.v_trav = tk.BooleanVar(value=False)
        ttk.Checkbutton(ed, text="Travado (a otimização não mexe)", variable=self.v_trav,
                        command=self.aplicar_editor).grid(row=4, column=0, columnspan=4, sticky="w", pady=3)
        ttk.Label(ed, text="Motivo da posição").grid(row=5, column=0, columnspan=4, sticky="w")
        self.t_mot = tk.Text(ed, height=3, width=44, bg=CARTAO, fg=TXT, insertbackground=TXT, relief="flat",
                             font=("DejaVu Sans", 9), wrap="word")
        self.t_mot.grid(row=6, column=0, columnspan=4, sticky="we")
        self.t_mot.bind("<FocusOut>", lambda e: self.aplicar_editor(recalc=False))
        self.l_info = ttk.Label(ed, text="", style="Sub.TLabel", wraplength=350, justify="left")
        self.l_info.grid(row=7, column=0, columnspan=4, sticky="w", pady=(4, 0))
        ttk.Button(f, text="Catálogo de canhões (dimensionar)…", style="Verde.TButton",
                   command=self.catalogo).pack(fill="x", pady=(10, 0))

    # ---------------------------------------------------------------- painel direito
    def _direita(self):
        f = ttk.Frame(self.root, padding=12, width=440); f.pack(side="right", fill="y"); f.pack_propagate(False)
        self.l_topo = ttk.Label(f, text="", style="Sub.TLabel"); self.l_topo.pack(anchor="w")
        self.secao(f, "Ajustes")
        a = ttk.Frame(f); a.pack(fill="x")
        ttk.Label(a, text="Pressão mínima nos canhões").grid(row=0, column=0, sticky="w")
        self.l_palvo = ttk.Label(a, text=""); self.l_palvo.grid(row=0, column=1, sticky="e")
        sc = ttk.Scale(a, from_=15, to=40, variable=self.v_palvo, orient="horizontal", length=400,
                       command=lambda v: self.l_palvo.configure(text=f"{float(v):.1f} mca"))
        sc.grid(row=1, column=0, columnspan=2, sticky="we"); sc.bind("<ButtonRelease-1>", lambda e: self.recalcular())
        ttk.Label(a, text="mais pressão = mais alcance = mais cano 75 mm", style="Sub.TLabel").grid(
            row=2, column=0, columnspan=2, sticky="w")
        ck = ttk.Frame(f); ck.pack(fill="x", pady=4)
        for txt, v in (("Vento NE", self.v_vento), ("Satélite", self.v_sat), ("Alcance", self.v_raio)):
            ttk.Checkbutton(ck, text=txt, variable=v, command=self.recalcular).pack(side="left", padx=(0, 10))
        op = ttk.Frame(f); op.pack(fill="x")
        ttk.Radiobutton(op, text="1 canhão de cada modelo, levado de hidrante em hidrante", value=False,
                        variable=self.v_fixo, command=self.recalcular).pack(anchor="w")
        ttk.Radiobutton(op, text="1 canhão fixo em cada posição", value=True, variable=self.v_fixo,
                        command=self.recalcular).pack(anchor="w")

        self.secao(f, "Indicadores")
        g = ttk.Frame(f); g.pack(fill="x")
        self.cards = {}
        for i, (k, tit) in enumerate((("cuc", "Uniformidade (CUC)"), ("seca", "Pouca água"), ("fora", "Água fora"),
                                      ("troca", "Trocas por dia"), ("bomba", "Bomba ligada"), ("gas", "Gasolina/rega"))):
            c = tk.Frame(g, bg=CARTAO); c.grid(row=i // 3, column=i % 3, padx=3, pady=3, sticky="nsew")
            barra = tk.Frame(c, bg=VERDE, width=4); barra.pack(side="left", fill="y")
            inn = tk.Frame(c, bg=CARTAO, padx=8, pady=6); inn.pack(side="left", fill="both", expand=True)
            tk.Label(inn, text=tit, bg=CARTAO, fg=SUAVE, font=("DejaVu Sans", 8)).pack(anchor="w")
            v = tk.Label(inn, text="–", bg=CARTAO, fg=TXT, font=("DejaVu Sans", 15, "bold")); v.pack(anchor="w")
            s_ = tk.Label(inn, text="", bg=CARTAO, fg=SUAVE, font=("DejaVu Sans", 7)); s_.pack(anchor="w")
            self.cards[k] = (barra, v, s_)
        for i in range(3):
            g.columnconfigure(i, weight=1)
        self.l_bomba = tk.Label(f, text="", bg=PAINEL, fg=SUAVE, font=("DejaVu Sans", 8), justify="left",
                                wraplength=410, anchor="w")
        self.l_bomba.pack(fill="x", pady=(6, 0))

        self.secao(f, "Lista de compra")
        cols = ("q", "item", "rs")
        self.tc = ttk.Treeview(f, columns=cols, show="headings", height=10)
        for c, t_, w, an in zip(cols, ("Qtd", "Item", "R$"), (40, 290, 80), ("center", "w", "e")):
            self.tc.heading(c, text=t_); self.tc.column(c, width=w, anchor=an)
        self.tc.tag_configure("opc", foreground=SUAVE)
        self.tc.pack(fill="x")
        tt = ttk.Frame(f); tt.pack(fill="x", pady=6)
        ttk.Label(tt, text="TOTAL", font=("DejaVu Sans", 11, "bold")).pack(side="left")
        self.l_total = tk.Label(tt, text="", bg=PAINEL, fg=VERDE, font=("DejaVu Sans", 18, "bold"))
        self.l_total.pack(side="right")
        self.l_total2 = ttk.Label(f, text="", style="Sub.TLabel"); self.l_total2.pack(anchor="e")
        self.secao(f, "Já temos")
        ttk.Label(f, text=f"Canhão Phelps 619 (~R$ 400) · Bomba Buffalo (R$ 1.900)\n{EXIST_50} m de cano 50 mm "
                          f"rosqueável (28 × R$ 50 = R$ 1.400)", style="Sub.TLabel").pack(anchor="w")

    # ---------------------------------------------------------------- mapa
    def _mapa(self):
        f = tk.Frame(self.root, bg=BG); f.pack(side="left", fill="both", expand=True)
        self.fig = Figure(facecolor=BG); self.ax = ax = self.fig.add_axes([0.005, 0.005, 0.99, 0.99])
        ax.set_facecolor("#0e1114"); ax.set_xticks([]); ax.set_yticks([])
        for sp in ax.spines.values():
            sp.set_color("#2c343c")
        img, ext = satelite_utm()
        self.h_sat = ax.imshow(img, origin="lower", extent=ext, zorder=0)
        self.h_lam = ax.imshow(np.full(XX.shape, np.nan), origin="lower", extent=EXT, cmap=CM_AGUA, alpha=.78,
                               vmin=0, vmax=LAMINA * 1.8, zorder=1, interpolation="bilinear")
        self.h_seca = ax.imshow(np.full(XX.shape, np.nan), origin="lower", extent=EXT,
                                cmap=LinearSegmentedColormap.from_list("s", [VERMELHO, VERMELHO]), alpha=.55,
                                vmin=0, vmax=1, zorder=2)
        ax.plot(*area.exterior.xy, "-", color="#f5e663", lw=1.8, zorder=3)
        ax.plot(*corrego.xy, "-", color="#5fd0ff", lw=3, zorder=3)
        ax.fill(*brejo.exterior.xy, color="#5fd0ff", alpha=.35, zorder=3, lw=0)
        ax.set_xlim(EXT[0], EXT[1]); ax.set_ylim(EXT[2], EXT[3]); ax.set_aspect("equal")
        sx, sy = EXT[0] + 12, EXT[2] + 12
        ax.plot([sx, sx + 50], [sy, sy], color="white", lw=3, zorder=8, solid_capstyle="butt")
        ax.text(sx + 25, sy + 4, "50 m", color="white", ha="center", fontsize=8, zorder=8, weight="bold")
        ax.annotate("N", xy=(EXT[1] - 14, EXT[3] - 10), xytext=(EXT[1] - 14, EXT[3] - 34), ha="center",
                    color="white", fontsize=10, weight="bold", zorder=8,
                    arrowprops=dict(arrowstyle="-|>", color="white", lw=1.6))
        leg = [Line2D([], [], color="#f5e663", lw=2, label="Lavoura"),
               Line2D([], [], color="#5fd0ff", lw=3, label="Córrego / brejo"),
               Line2D([], [], color="white", lw=4, label="Cano 75 mm"),
               Line2D([], [], color=LARANJA, lw=2.5, label="Cano 50 mm"),
               Line2D([], [], marker="o", ls="", mfc=VERDE, mec="white", ms=8, label="Canhão"),
               Line2D([], [], marker="D", ls="", mfc=VERDE, mec="white", ms=7, label="Canhão travado"),
               Line2D([], [], marker="s", ls="", mfc=AZUL, mec="white", ms=9, label="Bomba"),
               Line2D([], [], marker="s", ls="", mfc=VERMELHO, mec="none", alpha=.6, ms=9, label="Pouca água")]
        ax.legend(handles=leg, loc="upper left", fontsize=8, facecolor="#0e1114", edgecolor="#2c343c",
                  labelcolor=TXT, framealpha=.85).set_zorder(9)
        cax = self.fig.add_axes([0.70, 0.035, 0.26, 0.012])
        cb = self.fig.colorbar(self.h_lam, cax=cax, orientation="horizontal")
        cb.outline.set_visible(False); cb.ax.tick_params(labelsize=7, colors="white", length=0)
        cax.set_title("água por rega (mm)", fontsize=7.5, color="white", pad=2)
        self.canvas = FigureCanvasTkAgg(self.fig, master=f)
        tb = NavigationToolbar2Tk(self.canvas, f, pack_toolbar=False); tb.update()
        tb.pack(side="bottom", fill="x"); self.toolbar = tb
        self.canvas.get_tk_widget().pack(fill="both", expand=True)
        self.dyn = []
        # artistas do arraste: "animated" → fora do render completo, desenhados por blit
        self.a_drag, = ax.plot([], [], "o", ms=14, mfc="none", mec="white", mew=2, zorder=12, animated=True)
        self.a_dragc, = ax.plot([], [], "-", color="white", lw=1, zorder=12, animated=True)
        self.a_dragt = ax.text(0, 0, "", color="white", fontsize=8, zorder=12, animated=True,
                               bbox=dict(boxstyle="round,pad=0.25", fc="#0e1114", ec="none", alpha=.8))
        self.canvas.mpl_connect("button_press_event", self.on_press)
        self.canvas.mpl_connect("motion_notify_event", self.on_move)
        self.canvas.mpl_connect("button_release_event", self.on_release)
        self.canvas.mpl_connect("draw_event", self._guardar_fundo)

    def _guardar_fundo(self, _):
        self.fundo = self.canvas.copy_from_bbox(self.ax.bbox)

    # ---------------------------------------------------------------- cálculo + desenho
    def recalcular(self, *_):
        p = self.proj
        p["P_alvo"] = round(self.v_palvo.get() * 2) / 2; p["fixo_por_posicao"] = bool(self.v_fixo.get())
        self.l_palvo.configure(text=f"{p['P_alvo']:.1f} mca")
        nomes = [m["nome"] for m in p["catalogo"]]
        self.cb_novo["values"] = nomes; self.cb_mod["values"] = nomes
        if self.v_modelo_novo.get() not in nomes:
            self.v_modelo_novo.set(nomes[0])
        pts, tre, hid, mapa, mt = simular(p, self.v_vento.get())
        self.ult = dict(pts=pts, tre=tre, hid=hid, mapa=mapa, mt=mt)
        self.desenhar_mapa(); self.atualizar_lista(); self.atualizar_painel(); self.atualizar_editor()
        self.l_proj.configure(text=f"Projeto: {p['nome']}" + ("  (protegido)" if p.get("protegido") else "")
                              + f"\n{self.arq.name}")

    def desenhar_mapa(self):
        ax = self.ax
        for a in self.dyn:
            a.remove()
        self.dyn = []
        u = self.ult; p = self.proj
        self.h_sat.set_visible(self.v_sat.get())
        self.h_lam.set_data(np.where(u["mapa"] > 0.3, u["mapa"], np.nan))
        self.h_seca.set_data(np.where(DENTRO & (u["mapa"] < 0.5 * LAMINA), 1.0, np.nan) if p["canhoes"]
                             else np.full(XX.shape, np.nan))
        pts = u["pts"]
        for t in u["tre"]:
            (xa, ya), (xb, yb) = pts[t["i"]], pts[t["j"]]
            f = t["L75"] / t["L"] if t["L"] else 0
            xm, ym = xa + f * (xb - xa), ya + f * (yb - ya)
            if f > 0:
                self.dyn += ax.plot([xa, xm], [ya, ym], "-", color="white", lw=4, zorder=4, solid_capstyle="round")
            if f < 1:
                self.dyn += ax.plot([xm, xb], [ym, yb], "-", color=LARANJA, lw=2.5, zorder=4, solid_capstyle="round")
        for k, (c, h) in enumerate(zip(p["canhoes"], u["hid"])):
            x, y = c["x"], c["y"]
            cor = nivel(h["P"], 25, M["pressao_minima_aceita_mca"])
            if self.v_raio.get():
                th = np.radians(np.linspace(h["ini"], h["ini"] + h["larg"], 72))
                xx = x + h["R"] * np.cos(th); yy = y + h["R"] * np.sin(th)
                if h["larg"] < 359.9:
                    xx = np.r_[x, xx, x]; yy = np.r_[y, yy, y]
                self.dyn += ax.plot(xx, yy, "-", color="#ffe14d" if k == self.sel else "white",
                                    lw=1.4 if k == self.sel else .6, alpha=.9 if k == self.sel else .45, zorder=5)
            if k == self.sel:
                self.dyn += ax.plot(x, y, "o", ms=20, mfc="none", mec="#ffe14d", mew=2.5, zorder=6)
            self.dyn += ax.plot(x, y, "D" if c.get("travado") else "o", color=cor, mec="white", mew=1.5,
                                ms=10 if c.get("travado") else 11, zorder=7)
            self.dyn.append(ax.text(x, y, str(k + 1), ha="center", va="center", fontsize=6.5, weight="bold",
                                    color="white", zorder=8))
        self.dyn += ax.plot(*p["bomba"], "s", color=AZUL, mec="white", mew=1.5, ms=13, zorder=7)
        self.dyn.append(ax.annotate("BOMBA", p["bomba"], xytext=(0, 11), textcoords="offset points", ha="center",
                                    fontsize=7.5, weight="bold", color="white", zorder=8,
                                    bbox=dict(boxstyle="round,pad=0.25", fc=AZUL, ec="none")))
        self.canvas.draw()          # render completo uma vez; o draw_event guarda o fundo p/ o arraste

    def atualizar_lista(self):
        self.tree.delete(*self.tree.get_children())
        tags = {VERDE: "verde", AMARELO: "amarelo", VERMELHO: "vermelho"}
        for k, (c, h) in enumerate(zip(self.proj["canhoes"], self.ult["hid"])):
            self.tree.insert("", "end", iid=str(k), tags=(tags[nivel(h["P"], 25, M["pressao_minima_aceita_mca"])],),
                             values=(k + 1, c["modelo"].split(" (")[0], f"{h['P']:.0f}", f"{h['R']:.0f} m",
                                     f"{h['t_h']:.1f}", "sim" if c.get("travado") else ""))
        if self.sel is not None and self.sel < len(self.proj["canhoes"]):
            self.tree.selection_set(str(self.sel)); self.tree.see(str(self.sel))

    def atualizar_painel(self):
        p, u = self.proj, self.ult
        hid, mt = u["hid"], u["mt"]; n = len(p["canhoes"])
        horas = sum(h["t_h"] for h in hid)
        rend = CFG["bomba"]["rendimento"]["base"]
        gas = sum(9.81 * h["Q"] / 3600 * h["H"] / rend * h["t_h"] for h in hid) \
            * sum(CFG["bomba"]["consumo_L_kWh"].values()) / 2
        self.l_topo.configure(text=f"Rega a cada {TR} dias · {LAMINA:.0f} mm por rega · "
                                   f"{'com vento NE' if self.v_vento.get() else 'sem vento'}")

        def card(k, val, sub, cor):
            b, v, s_ = self.cards[k]; b.configure(bg=cor); v.configure(text=val); s_.configure(text=sub)
        card("cuc", f"{mt['cuc']*100:.0f} %", "bom ≥ 80 %", nivel(mt["cuc"], .8, .7))
        card("seca", f"{mt['seca']*100:.1f} %", "< ½ da média", nivel(mt["seca"], .05, .12, False))
        card("fora", f"{mt['fora']*100:.0f} %", "perdida", nivel(mt["fora"], .05, .1, False))
        card("troca", f"{n/TR:.1f}", f"{n} posições/rega", nivel(n / TR, 1.5, 2.5, False))
        card("bomba", f"{horas/TR:.1f} h/dia", f"{horas:.0f} h por rega", nivel(horas / TR, 6, 9, False))
        card("gas", f"{gas:.0f} L", "estimativa", AZUL)
        if hid:
            pior = max(hid, key=lambda h: h["Q"] * h["H"])
            kw = 9.81 * pior["Q"] / 3600 * pior["H"] / rend
            ok = kw <= 4.0
            self.l_bomba.configure(
                text=f"Pressão mínima {min(h['P'] for h in hid):.1f} mca · ponto mais pesado {pior['Q']:.1f} m³/h "
                     f"a {pior['H']:.0f} mca → {kw:.1f} kW no eixo.\n"
                     + ("✔ dentro do motor 7 cv (~4,0 kW)" if ok else
                        "⚠ acima dos ~4,0 kW do motor 7 cv – estrangular o registro nesse ponto"),
                fg=VERDE if ok else AMARELO)
        else:
            self.l_bomba.configure(text="Sem canhões. Marque “Adicionar ao clicar” e clique no mapa "
                                        "(ou botão direito no mapa).", fg=SUAVE)
        L50, L75, itens = materiais(p, u["tre"])
        self.tc.delete(*self.tc.get_children())
        tot = opc = 0.0
        for nome, q, pr, obs in itens:
            o = "opcional" in nome
            self.tc.insert("", "end", values=(q, nome.replace(" (opcional)", " – opcional"),
                                              f"{q*pr:,.0f}".replace(",", ".")), tags=("opc",) if o else ())
            tot += q * pr; opc += q * pr if o else 0
        self.l_total.configure(text=brl(tot - opc))
        self.l_total2.configure(text=f"com válvula de alívio: {brl(tot)} · cano 50 mm {L50:.0f} m · 75 mm {L75:.0f} m")
        self.ult["itens"] = itens

    # ---------------------------------------------------------------- editor do canhão
    def atualizar_editor(self):
        if self.sel is None or self.sel >= len(self.proj["canhoes"]):
            self.sel = None
            self.l_sel.configure(text="Nenhum – clique num canhão no mapa ou na lista")
            self.l_info.configure(text=""); self.t_mot.delete("1.0", "end"); return
        c = self.proj["canhoes"][self.sel]; h = self.ult["hid"][self.sel]
        self.l_sel.configure(text=f"Canhão nº {self.sel + 1}")
        self.v_mod.set(c["modelo"]); self.v_sauto.set(c.get("setor_auto", True)); self.v_trav.set(c.get("travado", False))
        self.v_ini.set(round(h["ini"])); self.v_larg.set(round(h["larg"]))
        st = "disabled" if self.v_sauto.get() else "normal"
        self.sp_ini.configure(state=st); self.sp_larg.configure(state=st)
        self.t_mot.delete("1.0", "end"); self.t_mot.insert("1.0", c.get("motivo", ""))
        m = {mm["nome"]: mm for mm in self.proj["catalogo"]}[c["modelo"]]
        self.l_info.configure(text=f"Chega {h['P']:.1f} mca → {h['Q']:.1f} m³/h, raio {h['R']:.1f} m "
                                   f"(nominal {m['raio_m']} m a {m['pressao_nominal_mca']} mca). Rega {h['t_h']:.1f} h "
                                   f"num setor de {h['larg']:.0f}°. Cota do terreno {z(c['x'], c['y']):.1f} m.")

    def aplicar_editor(self, recalc=True):
        if self.sel is None or self.sel >= len(self.proj["canhoes"]):
            return
        c = self.proj["canhoes"][self.sel]
        c["modelo"] = self.v_mod.get() or c["modelo"]
        c["setor_auto"] = bool(self.v_sauto.get()); c["travado"] = bool(self.v_trav.get())
        try:
            c["ini"] = float(self.v_ini.get()) % 360; c["larg"] = min(360.0, max(30.0, float(self.v_larg.get())))
        except (tk.TclError, ValueError):
            pass
        c["motivo"] = self.t_mot.get("1.0", "end").strip()
        if recalc:
            self.recalcular()

    def _sel_lista(self, _):
        s = self.tree.selection()
        if s and int(s[0]) != self.sel:
            self.aplicar_editor(recalc=False)
            self.sel = int(s[0]); self.desenhar_mapa(); self.atualizar_editor()

    def mover_ordem(self, d):
        i = self.sel
        if i is None or not (0 <= i + d < len(self.proj["canhoes"])):
            return
        self.aplicar_editor(recalc=False)
        cs = self.proj["canhoes"]; cs[i], cs[i + d] = cs[i + d], cs[i]; self.sel = i + d; self.recalcular()

    def remover(self):
        if self.sel is not None:
            self.proj["canhoes"].pop(self.sel); self.sel = None; self.recalcular()

    # ---------------------------------------------------------------- mouse (arraste por blit)
    def perto(self, ev):
        if ev.xdata is None:
            return None, None
        tol = (self.ax.get_xlim()[1] - self.ax.get_xlim()[0]) / 60
        if math.dist((ev.xdata, ev.ydata), self.proj["bomba"]) < tol:
            return "bomba", None
        for i, c in enumerate(self.proj["canhoes"]):
            if math.dist((ev.xdata, ev.ydata), (c["x"], c["y"])) < tol:
                return "canhao", i
        return None, None

    def on_press(self, ev):
        if ev.inaxes is not self.ax or self.toolbar.mode:
            return
        tipo, i = self.perto(ev)
        if ev.button == 3:
            if tipo == "canhao":
                self.proj["canhoes"].pop(i); self.sel = None
            elif tipo is None:
                self.adicionar(ev.xdata, ev.ydata)
            self.recalcular(); return
        if tipo is None:
            if self.v_add.get():
                self.adicionar(ev.xdata, ev.ydata); self.recalcular()
            return
        if tipo == "canhao" and i != self.sel:
            self.aplicar_editor(recalc=False); self.sel = i; self.atualizar_editor()
            self.tree.selection_set(str(i)); self.tree.see(str(i))
        R = self.ult["hid"][i]["R"] if tipo == "canhao" else 0
        self.drag = dict(tipo=tipo, i=i, R=R, moveu=False)

    def adicionar(self, x, y):
        self.aplicar_editor(recalc=False)
        self.proj["canhoes"].append(dict(x=x, y=y, modelo=self.v_modelo_novo.get(), setor_auto=True, ini=0.0,
                                         larg=360.0, travado=False, motivo=""))
        self.sel = len(self.proj["canhoes"]) - 1

    def on_move(self, ev):
        d = self.drag
        if d is None or ev.xdata is None or self.fundo is None:
            return
        if d["tipo"] == "bomba":
            q = nearest_points(margem, Point(ev.xdata, ev.ydata))[0]; xy = (q.x, q.y)
        else:
            xy = (ev.xdata, ev.ydata)
        d["xy"] = xy; d["moveu"] = True
        self.a_drag.set_data([xy[0]], [xy[1]])
        if d["R"]:
            th = np.linspace(0, 2 * np.pi, 72)
            self.a_dragc.set_data(xy[0] + d["R"] * np.cos(th), xy[1] + d["R"] * np.sin(th))
        self.a_dragt.set_position((xy[0] + 3, xy[1] + 3))
        self.a_dragt.set_text(f"cota {z(*xy):.1f} m" + ("" if d["tipo"] == "bomba" else f" · nº {d['i'] + 1}"))
        self.canvas.restore_region(self.fundo)
        for a in (self.a_dragc, self.a_drag, self.a_dragt):
            self.ax.draw_artist(a)
        self.canvas.blit(self.ax.bbox)

    def on_release(self, ev):
        d = self.drag; self.drag = None
        if d is None:
            return
        self.a_drag.set_data([], []); self.a_dragc.set_data([], []); self.a_dragt.set_text("")
        if d["moveu"]:
            if d["tipo"] == "bomba":
                self.proj["bomba"] = list(d["xy"])
            else:
                c = self.proj["canhoes"][d["i"]]
                if c.get("travado"):
                    messagebox.showinfo("Travado", f"O canhão nº {d['i'] + 1} está travado. Destrave no editor para mover.")
                else:
                    c["x"], c["y"] = d["xy"]
            self.recalcular()
        else:
            self.desenhar_mapa()        # só seleção

    # ---------------------------------------------------------------- projetos
    def novo(self):
        nome = simpledialog.askstring("Novo projeto do zero", "Nome do projeto:", parent=self.root)
        if not nome:
            return
        self.aplicar_editor(recalc=False)
        self.proj = dict(nome=nome, protegido=False, bomba=list(self.proj["bomba"]), P_alvo=self.proj["P_alvo"],
                         fixo_por_posicao=False, catalogo=copy.deepcopy(self.proj["catalogo"]), canhoes=[])
        self.arq = PROJ_DIR / (nome.strip().replace(" ", "_").replace("/", "-") + ".json")
        self.sel = None; self.v_add.set(True); self.v_fixo.set(False)
        self.recalcular()

    def abrir(self):
        a = filedialog.askopenfilename(initialdir=PROJ_DIR, filetypes=[("Projeto", "*.json")], parent=self.root)
        if a:
            self.arq = Path(a); self.proj = abrir_projeto(self.arq); self.sel = None
            self.v_palvo.set(self.proj["P_alvo"]); self.v_fixo.set(self.proj["fixo_por_posicao"])
            self.recalcular()

    def salvar(self):
        self.aplicar_editor(recalc=False)
        if self.proj.get("protegido") or self.arq == ARQ_ATUAL:
            messagebox.showinfo("Projeto protegido", "O projeto atual fica guardado como está. Escolha outro nome.")
            return self.salvar_como()
        self._gravar()

    def salvar_como(self):
        self.aplicar_editor(recalc=False)
        a = filedialog.asksaveasfilename(initialdir=PROJ_DIR, defaultextension=".json",
                                         filetypes=[("Projeto", "*.json")], parent=self.root)
        if not a:
            return
        if Path(a).resolve() == ARQ_ATUAL.resolve():
            messagebox.showerror("Projeto protegido", "Esse nome é do projeto atual protegido. Escolha outro.")
            return
        self.arq = Path(a); self.proj["protegido"] = False
        self.proj["nome"] = self.arq.stem.replace("_", " ")
        self._gravar(); self.recalcular()

    def _gravar(self):
        p = copy.deepcopy(self.proj)
        for c, h in zip(p["canhoes"], self.ult["hid"]):
            c["resultado"] = dict(P_mca=round(h["P"], 2), Q_m3h=round(h["Q"], 2), R_m=round(h["R"], 2),
                                  t_h=round(h["t_h"], 2), setor_ini=h["ini"], setor_larg=h["larg"])
        p["metricas"] = {k: float(v) for k, v in self.ult["mt"].items()}
        self.arq.write_text(json.dumps(p, indent=1, ensure_ascii=False), encoding="utf-8")
        base = SAIDAS / f"simulador_{self.arq.stem}"
        with open(f"{base}_materiais.csv", "w", newline="", encoding="utf-8") as f:
            w = csv.writer(f); w.writerow(["item", "quantidade", "preco_unit_R$", "total_R$", "obs"])
            for nome, q, pr, obs in self.ult["itens"]:
                w.writerow([nome, q, f"{pr:.2f}", f"{q*pr:.2f}", obs])
        self.fig.savefig(f"{base}_mapa.png", dpi=130, facecolor=BG)
        messagebox.showinfo("Salvo", f"{self.arq}\nsaidas/{base.name}_materiais.csv\nsaidas/{base.name}_mapa.png")

    # ---------------------------------------------------------------- catálogo (dimensionamento)
    def catalogo(self):
        w = tk.Toplevel(self.root); w.title("Catálogo de canhões – dimensionar"); w.configure(bg=PAINEL)
        w.geometry("1000x480")
        campos = (("nome", "Nome", 30), ("vazao_m3h", "Vazão (m³/h)", 9), ("pressao_nominal_mca", "Pressão nominal (mca)", 9),
                  ("raio_m", "Raio nominal (m)", 9), ("preco", "Preço (R$)", 9), ("ja_tem", "Já tem (qtd)", 6),
                  ("angulo_min", "Setor mínimo (° – 360 = giro completo)", 6), ("fonte", "Fonte / observação", 50))
        tv = ttk.Treeview(w, columns=[c[0] for c in campos[:7]], show="headings", height=8)
        for k, t_, wd in campos[:7]:
            tv.heading(k, text=t_.split(" (")[0]); tv.column(k, width=wd * 9, anchor="w" if k == "nome" else "center")
        tv.pack(fill="x", padx=10, pady=10)
        fr = ttk.Frame(w, padding=10); fr.pack(fill="x")
        vs = {}
        for i, (k, t_, wd) in enumerate(campos):
            ttk.Label(fr, text=t_).grid(row=i // 2, column=(i % 2) * 2, sticky="w", padx=(0, 6), pady=2)
            vs[k] = tk.StringVar(); ttk.Entry(fr, textvariable=vs[k], width=wd + 10).grid(
                row=i // 2, column=(i % 2) * 2 + 1, sticky="w", pady=2)
        cat = self.proj["catalogo"]

        def listar():
            tv.delete(*tv.get_children())
            for j, m in enumerate(cat):
                tv.insert("", "end", iid=str(j), values=[m.get(k, "") for k, _, _ in campos[:7]])

        def selecionar(_):
            s = tv.selection()
            if s:
                for k in vs:
                    vs[k].set(str(cat[int(s[0])].get(k, "")))

        def num(k, padrao=None):
            t_ = vs[k].get().strip().replace(",", ".")
            return float(t_) if t_ else padrao

        def ler():
            try:
                m = dict(nome=vs["nome"].get().strip(), vazao_m3h=num("vazao_m3h"), pressao_nominal_mca=num("pressao_nominal_mca"),
                         raio_m=num("raio_m"), preco=num("preco", 0.0), ja_tem=int(num("ja_tem", 0)),
                         angulo_min=num("angulo_min", 180.0), fonte=vs["fonte"].get().strip() or "INFORMADO pelo produtor")
                if None in (m["vazao_m3h"], m["pressao_nominal_mca"], m["raio_m"]) or min(
                        m["vazao_m3h"], m["pressao_nominal_mca"], m["raio_m"]) <= 0:
                    raise ValueError
            except ValueError:
                messagebox.showerror("Catálogo", "Confira vazão, pressão e raio (números > 0).", parent=w); return None
            if not m["nome"]:
                messagebox.showerror("Catálogo", "Dê um nome ao modelo.", parent=w); return None
            return m

        def adicionar():
            m = ler()
            if m:
                if any(x["nome"] == m["nome"] for x in cat):
                    messagebox.showerror("Catálogo", "Já existe um modelo com esse nome.", parent=w); return
                cat.append(m); listar(); self.recalcular()

        def atualizar():
            s = tv.selection(); m = ler()
            if s and m:
                antigo = cat[int(s[0])]["nome"]; cat[int(s[0])] = m
                for c in self.proj["canhoes"]:
                    if c["modelo"] == antigo:
                        c["modelo"] = m["nome"]
                if self.v_modelo_novo.get() == antigo:
                    self.v_modelo_novo.set(m["nome"])
                listar(); self.recalcular()

        def apagar():
            s = tv.selection()
            if not s or len(cat) == 1:
                return
            nome = cat[int(s[0])]["nome"]
            if any(c["modelo"] == nome for c in self.proj["canhoes"]):
                messagebox.showerror("Catálogo", "Há canhões usando esse modelo. Troque-os antes.", parent=w); return
            cat.pop(int(s[0])); listar(); self.recalcular()

        def todos():
            s = tv.selection()
            if s:
                for c in self.proj["canhoes"]:
                    c["modelo"] = cat[int(s[0])]["nome"]
                self.recalcular()

        def novos():
            s = tv.selection()
            if s:
                self.v_modelo_novo.set(cat[int(s[0])]["nome"])
        tv.bind("<<TreeviewSelect>>", selecionar)
        bb = ttk.Frame(w, padding=10); bb.pack(fill="x")
        ttk.Button(bb, text="Adicionar modelo", style="Verde.TButton", command=adicionar).pack(side="left")
        ttk.Button(bb, text="Atualizar selecionado", command=atualizar).pack(side="left", padx=6)
        ttk.Button(bb, text="Apagar", style="Verm.TButton", command=apagar).pack(side="left")
        ttk.Button(bb, text="Usar em TODOS os canhões", command=todos).pack(side="right")
        ttk.Button(bb, text="Usar nos novos", command=novos).pack(side="right", padx=6)
        ttk.Label(w, text="Raio real em cada posição = raio nominal × (pressão que chega ÷ pressão nominal)^0,3 "
                          "[ESTIMATIVA]. Sem tabela do fabricante, escreva ESTIMATIVA na fonte.",
                  style="Sub.TLabel").pack(anchor="w", padx=10)
        listar()


if __name__ == "__main__":
    root = tk.Tk()
    app = App(root)
    if "--teste" in sys.argv:
        root.update()
        app.sel = 0; app.recalcular(); root.update()
        root.after(200, lambda: (root.update(), _print(root)))

        def _print(r):
            import subprocess
            r.update()
            app.fig.savefig(SAIDAS / "simulador_print.png", dpi=110, facecolor=BG)
            print("ok"); r.destroy()
        root.mainloop()
    else:
        root.mainloop()
