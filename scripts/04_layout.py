"""ETAPAS 4 e 5 – Posição dos aspersores e simulação da lâmina de água numa grade de 1 m.

Decisão do produtor (21/12): manter a bomba Buffalo e ter UM CANHÃO FIXO POR POSIÇÃO
(o operador só abre/fecha registros). Por isso a otimização penaliza cada posição de canhão
(≈ R$ 1.000 cada) e testa também aspersores B (NY-30, baratos) na borda.

Compara duas estratégias:
  E1 "canhões na borda": fileira de canhões em MEIA-VOLTA encostada na borda + canhões no miolo.
  E2 "misto": aspersores B fixos perto da borda + canhões só no miolo.

Regras:
  * raio do canhão = raio na pressão que a bomba consegue entregar no ponto mais longe (conta à mão,
    linha de 75 mm) → lado da segurança;
  * espaçamento 55-65 % do diâmetro molhado (enunciado) como ponto de partida;
  * canhão perto da borda vira SETORIAL (gira só para dentro, mínimo 180°) e fica um tempo
    proporcional ao ângulo (meia-volta = meio tempo) → mesma lâmina por m²;
  * ajuste fino: cada canhão é movido alguns metros, ou retirado, se isso melhorar a nota;
  * nota (menor = melhor) = (1 − CUC) + peso × água fora + 3 × água em zona sensível
    (córrego e brejo) + penalidade por canhão + penalidade por aspersor B;
  * vento [ESTIMATIVA]: vem de NE (INMET) → empurra o padrão para SW e encurta o lado contra o vento.

Saídas: dados/layout.json, dados/lamina_*.npy, saidas/lamina.png, saidas/lamina_vento.png,
        saidas/lamina_alternativa.png
"""
import math

import geopandas as gpd
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
import shapely
from shapely.geometry import Point

from comum import (CFG, DADOS, SAIDAS, coef_emissor, ler_json, ponto_operacao_manual, raio_na_pressao,
                   salvar_json)

A0, B, L = CFG["aspersor_A"], CFG["aspersor_B"], CFG["layout"]
GEO = DADOS / "geometria.gpkg"
area = gpd.read_file(GEO, layer="area").geometry[0]
corrego = gpd.read_file(GEO, layer="corrego").geometry[0]
brejo = gpd.read_file(GEO, layer="brejo_area").geometry[0]
dem = ler_json("demanda.json")
rel = ler_json("relevo.json")
PEN_A = L["penalidade_posicao_canhao"]
PEN_B = L["penalidade_aspersor_B"]

# ---------------------------------------------------------------- canhão na pressão real (pior ponto)
d75 = CFG["tubos"]["opcoes"]["75"]["d_int_mm"]
dist_max = max(Point(c).distance(corrego) for c in area.exterior.coords)
dz_max = rel["z_max"] - rel["z_bomba"] + A0["altura_tubo_subida_m"]
Qop, Hop, Pop, _ = ponto_operacao_manual(coef_emissor(A0), dz_max, [(dist_max * CFG["tubos"]["folga_desenho"], d75)])
A = dict(A0, raio_m=round(raio_na_pressao(A0, Pop), 1), vazao_m3h=round(Qop, 2))
print("ETAPA 4 – LAYOUT")
print(f"  canhão no ponto mais longe/alto (linha 75 mm, {dist_max:.0f} m): {Pop:.1f} mca, {Qop:.1f} m³/h, "
      f"raio {A['raio_m']} m (nominal {A0['raio_m']} m) → usado no layout")

# ---------------------------------------------------------------- grade de 1 m
CEL = L["grade_simulacao_m"]
MARG = A0["raio_m"] * 1.2
x0, y0, x1, y1 = area.bounds
xs = np.arange(x0 - MARG, x1 + MARG, CEL) + CEL / 2
ys = np.arange(y0 - MARG, y1 + MARG, CEL) + CEL / 2
XX, YY = np.meshgrid(xs, ys)
EXT = (xs[0] - CEL / 2, xs[-1] + CEL / 2, ys[0] - CEL / 2, ys[-1] + CEL / 2)
DENTRO = shapely.contains_xy(area, XX, YY)
SENSIVEL = shapely.contains_xy(corrego.buffer(L["buffer_corrego_m"]).union(brejo), XX, YY) & ~DENTRO

DIR_VENTO = {"N": 90, "NE": 45, "E": 0, "SE": -45, "S": -90, "SW": -135, "W": 180, "NW": 135}
ANG_CONTRA = math.radians(DIR_VENTO[CFG["clima"]["direcao_vento_predominante"]])   # de onde vem o vento


def perfil(u, tipo):
    """Forma da lâmina x distância relativa u = r/R  [ESTIMATIVA – sem ensaio do fabricante]."""
    if tipo == "eliptico":
        return np.sqrt(np.clip(1 - u ** 2, 0, None))
    return np.clip(1 - u, 0, None)        # triangular


_carimbos = {}


def carimbo(R, tipo, ini=0.0, larg=360.0, vento=False):
    """Lâmina relativa (soma = 1) numa janela quadrada centrada no aspersor (com cache)."""
    chave = (R, tipo, round(ini, 1), round(larg, 1), vento)
    if chave in _carimbos:
        return _carimbos[chave]
    n = int(math.ceil(R * 1.15 / CEL))
    d = np.arange(-n, n + 1) * CEL
    DX, DY = np.meshgrid(d, d)
    if vento:
        s = L["vento_desloc_frac_raio"] * R
        DX = DX + s * math.cos(ANG_CONTRA)       # centro empurrado a favor do vento
        DY = DY + s * math.sin(ANG_CONTRA)
    r = np.hypot(DX, DY)
    phi = np.degrees(np.arctan2(DY, DX)) % 360
    Ref = R
    if vento:
        Ref = R * (1 - L["vento_encurta_frac_raio"] * np.clip(np.cos(np.radians(phi) - ANG_CONTRA), 0, None))
    f = perfil(r / Ref, tipo)
    if larg < 359.9:
        f = np.where(((phi - ini) % 360) <= larg, f, 0.0)
    _carimbos[chave] = (f / f.sum(), n)
    return _carimbos[chave]


def remendo(x, y, stamp, n, volume_m3):
    """Contribuição de um aspersor: (fatia do mapa, lâmina em mm)."""
    ci = int(round((x - xs[0]) / CEL)); ri = int(round((y - ys[0]) / CEL))
    r0, r1 = max(ri - n, 0), min(ri + n + 1, len(ys))
    c0, c1 = max(ci - n, 0), min(ci + n + 1, len(xs))
    sub = stamp[r0 - (ri - n):r1 - (ri - n), c0 - (ci - n):c1 - (ci - n)] * volume_m3 / CEL ** 2 * 1000
    return (slice(r0, r1), slice(c0, c1)), sub


_setores = {}


def setor(x, y, R=None):
    """Setor do canhão: maior arco contínuo de direções que ficam ≥70 % dentro da área."""
    R = R or A["raio_m"]
    chave = (round(x * 2) / 2, round(y * 2) / 2)
    if chave in _setores:
        return _setores[chave]
    angs = np.arange(0, 360, 5)
    rr = np.linspace(0.15 * R, R, 10)
    PX = x + np.outer(np.cos(np.radians(angs)), rr)
    PY = y + np.outer(np.sin(np.radians(angs)), rr)
    bons = shapely.contains_xy(area, PX, PY).mean(axis=1) >= 0.7
    if bons.all():
        res = (0.0, 360.0)
    else:
        k = int(np.argmin(bons)); rot = np.roll(bons, -k)
        melhor, i = (0, 0), 0
        while i < len(rot):
            if rot[i]:
                j = i
                while j < len(rot) and rot[j]:
                    j += 1
                if j - i > melhor[1] - melhor[0]:
                    melhor = (i, j)
                i = j
            else:
                i += 1
        ini = angs[(melhor[0] + k) % len(angs)] - 2.5
        larg = (melhor[1] - melhor[0]) * 5.0
        if larg >= 300:
            res = (0.0, 360.0)
        else:
            if larg < A["angulo_minimo_setor"]:
                ini -= (A["angulo_minimo_setor"] - larg) / 2
                larg = A["angulo_minimo_setor"]
            res = (ini % 360, larg)
    _setores[chave] = res
    return res


def contrib_canhao(x, y, vento=False):
    ini, larg = setor(x, y)
    st, n = carimbo(A["raio_m"], A["perfil"], ini, larg, vento)
    t_rel = larg / 360.0
    return remendo(x, y, st, n, A["vazao_m3h"] * t_rel), dict(x=x, y=y, setor_ini=ini, setor_larg=larg, t_rel=t_rel)


def contrib_B(x, y, t_rel, vento=False):
    st, n = carimbo(B["raio_m"], B["perfil"], vento=vento)
    return remendo(x, y, st, n, B["vazao_m3h"] * t_rel)


def metricas(mapa):
    d = mapa[DENTRO]; m = d.mean(); tot = mapa.sum()
    if m <= 0:
        return dict(media=0.0, cuc=0.0, du=0.0, seca_frac=1.0, fora_frac=0.0, sensivel_frac=0.0)
    q = np.sort(d)[: max(1, len(d) // 4)].mean()
    return dict(media=float(m), cuc=float(1 - np.abs(d - m).mean() / m), du=float(q / m),
                seca_frac=float((d < L["limiar_seco_frac"] * m).mean()),
                fora_frac=float(mapa[~DENTRO].sum() / tot), sensivel_frac=float(mapa[SENSIVEL].sum() / tot))


PEN_M = 0.0          # penalidade por metro de tubo principal (ligada só na estratégia econômica)
P_BOMBA = None


def comprimento_tubo(pos):
    """Comprimento da árvore mínima (MST) bomba + posições ≈ metros de linha principal."""
    if not pos:
        return 0.0
    from scipy.sparse.csgraph import minimum_spanning_tree
    pts = np.array([P_BOMBA] + list(pos))
    dm_ = np.hypot(pts[:, None, 0] - pts[None, :, 0], pts[:, None, 1] - pts[None, :, 1])
    return float(minimum_spanning_tree(dm_).sum())


def nota(mt, nA, nB=0, pos=None):
    j = (1 - mt["cuc"]) + L["peso_agua_fora"] * mt["fora_frac"] + 3 * mt["sensivel_frac"] + PEN_A * nA + PEN_B * nB
    if PEN_M and pos is not None:
        j += PEN_M * comprimento_tubo(pos)
    return j


# ------------------------------------------------- geometria auxiliar
ret = area.minimum_rotated_rectangle
c = list(ret.exterior.coords)
p, q = max(((c[i], c[i + 1]) for i in range(4)), key=lambda s: math.dist(*s))
TETA = math.atan2(q[1] - p[1], q[0] - p[0])
cx, cy = area.centroid.x, area.centroid.y
interior = area.buffer(-2.0)


def grade(S, ox, oy, tipo, regiao):
    pts = []
    pv = S * (math.sqrt(3) / 2 if tipo == "triangular" else 1)
    for j in range(-9, 10):
        for i in range(-9, 10):
            u = ox + i * S + (S / 2 if tipo == "triangular" and j % 2 else 0)
            v = oy + j * pv
            x = cx + u * math.cos(TETA) - v * math.sin(TETA)
            y = cy + u * math.sin(TETA) + v * math.cos(TETA)
            if regiao.contains(Point(x, y)):
                pts.append((x, y))
    return pts


def anel(S, fase, recuo):
    """Pontos a cada ~S m ao longo da borda, recuados para dentro."""
    lin = area.buffer(-recuo).exterior
    n = max(3, round(lin.length / S)); passo = lin.length / n
    return [(lin.interpolate((fase + k) * passo % lin.length).x, lin.interpolate((fase + k) * passo % lin.length).y)
            for k in range(n)]


# ------------------------------------------------- avaliação incremental e ajuste fino
class Arranjo:
    """Guarda o mapa somado e permite mover/retirar um canhão sem recalcular tudo."""

    def __init__(self, canhoes, bs=(), tB=0.0, desc=""):
        self.desc = desc
        self.bs = list(bs); self.tB = tB
        self.mapa = np.zeros_like(XX)
        for x, y in self.bs:
            sl, sub = contrib_B(x, y, tB); self.mapa[sl] += sub
        self.pos = list(canhoes); self.cont = []
        for x, y in self.pos:
            (sl, sub), info = contrib_canhao(x, y)
            self.cont.append((sl, sub, info)); self.mapa[sl] += sub
        self.mt = metricas(self.mapa); self.J = nota(self.mt, len(self.pos), len(self.bs), self.pos)

    def _aceitar(self, m, nA, pos=None):
        mt = metricas(m); J = nota(mt, nA, len(self.bs), pos)
        return (mt, J) if J < self.J - 1e-4 else None

    def tentar_mover(self, i, x, y):
        sl0, sub0, _ = self.cont[i]
        (sl, sub), info = contrib_canhao(x, y)
        m = self.mapa.copy(); m[sl0] -= sub0; m[sl] += sub
        ok = self._aceitar(m, len(self.pos), self.pos[:i] + [(x, y)] + self.pos[i + 1:])
        if ok:
            self.mapa, (self.mt, self.J) = m, ok
            self.pos[i] = (x, y); self.cont[i] = (sl, sub, info)
        return bool(ok)

    def tentar_remover(self, i):
        sl0, sub0, _ = self.cont[i]
        m = self.mapa.copy(); m[sl0] -= sub0
        ok = self._aceitar(m, len(self.pos) - 1, self.pos[:i] + self.pos[i + 1:])
        if ok:
            self.mapa, (self.mt, self.J) = m, ok
            del self.pos[i]; del self.cont[i]
        return bool(ok)


def refinar(arr):
    for rodada in range(3):
        antes = arr.J
        for passo in (4.0, 2.0, 1.0):
            mudou = True
            while mudou:
                mudou = False
                for i in range(len(arr.pos)):
                    for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)):
                        nx_, ny_ = arr.pos[i][0] + dx * passo, arr.pos[i][1] + dy * passo
                        if interior.contains(Point(nx_, ny_)) and arr.tentar_mover(i, nx_, ny_):
                            mudou = True
        i = 0
        while i < len(arr.pos):
            if not arr.tentar_remover(i):
                i += 1
        if arr.J > antes - 1e-4:
            break
    return arr


def espacamentos(R, fracs=(0.55, 0.60, 0.65, 0.70, 0.75)):
    """Partimos dos 55-65 % do enunciado e testamos até 75 % (menos canhões)."""
    return [round(f * 2 * R, 1) for f in fracs]


# ------------------------------------------------- E1: canhões na borda + miolo
cands = []
for S in espacamentos(A["raio_m"]):
    for recuo in (3.0, 6.0):
        for fase in (0.0, 0.33, 0.67):
            borda = anel(S, fase, recuo)
            for tipo in ("retangular", "triangular"):
                for ox in np.linspace(0, S, 3, endpoint=False):
                    for oy in np.linspace(0, S, 3, endpoint=False):
                        arr = Arranjo(borda + grade(S, ox, oy, tipo, area.buffer(-0.6 * S)),
                                      desc=f"E1 – canhões na borda (meia-volta) + miolo; espaçamento inicial {S} m")
                        cands.append(arr)
cands.sort(key=lambda a: a.J)
E1 = min((refinar(a) for a in cands[:3]), key=lambda a: a.J)
print(f"  E1 canhões na borda: {len(E1.pos)} canhões, CUC {E1.mt['cuc']*100:.0f} %, DU {E1.mt['du']*100:.0f} %, "
      f"fora {E1.mt['fora_frac']*100:.0f} %, nota {E1.J:.3f}")

# ------------------------------------------------- E2: B fixos na borda + canhões no miolo
cands = []
for SB in (round(0.55 * 2 * B["raio_m"], 1), round(0.65 * 2 * B["raio_m"], 1)):
    for rb in (5.0, 8.0):
        bsB = anel(SB, 0.0, rb)
        for S in espacamentos(A["raio_m"]):
            D_can = A["vazao_m3h"] / S ** 2                            # m/h-relativa dos canhões
            tB0 = D_can * SB * (2 * B["raio_m"] * 0.75) / B["vazao_m3h"]
            for tipo in ("retangular", "triangular"):
                for ox in np.linspace(0, S, 3, endpoint=False):
                    for oy in np.linspace(0, S, 3, endpoint=False):
                        pos = grade(S, ox, oy, tipo, area.buffer(-(rb + 8)))
                        if not pos:
                            continue
                        for k in (0.5, 0.75, 1.0):
                            cands.append(Arranjo(pos, bsB, tB0 * k,
                                                 desc=f"E2 – misto: {len(bsB)} aspersores B fixos na borda + canhões no miolo"))
cands.sort(key=lambda a: a.J)
E2 = min((refinar(a) for a in cands[:3]), key=lambda a: a.J)
print(f"  E2 misto: {len(E2.pos)} canhões + {len(E2.bs)} B, CUC {E2.mt['cuc']*100:.0f} %, "
      f"DU {E2.mt['du']*100:.0f} %, fora {E2.mt['fora_frac']*100:.0f} %, nota {E2.J:.3f}")

# ------------------------------------------------- E3: ECONÔMICO (agricultura familiar)
# Só canhões, o MÍNIMO de posições (cada posição = uma troca feita pelo operador), operando com
# 2 canhões em revezamento. Penalidade maior por posição; espaçamento até 80 % do diâmetro.
PEN_A = L["penalidade_posicao_economica"]
# custo do tubo entra na nota: R$/m do PVC escolhido ÷ (R$ por ponto de nota)
PEN_M = CFG["tubos"]["opcoes"]["75"]["preco_pn60"] / 6 / L["reais_por_ponto_de_nota"] if L["reais_por_ponto_de_nota"] else 0.0
from shapely.ops import nearest_points as _np
P_BOMBA = tuple(_np(corrego, area)[0].coords[0])[:2]
cands = []
for S in espacamentos(A["raio_m"], (0.60, 0.65, 0.70, 0.75, 0.80)):
    for com_borda in (True, False):
        for fase in ((0.0, 0.5) if com_borda else (0.0,)):
            borda = anel(S, fase, 6.0) if com_borda else []
            for tipo in ("retangular", "triangular"):
                for ox in np.linspace(0, S, 4, endpoint=False):
                    for oy in np.linspace(0, S, 4, endpoint=False):
                        miolo_ = grade(S, ox, oy, tipo, area.buffer(-0.6 * S) if com_borda else interior)
                        if borda + miolo_:
                            cands.append(Arranjo(borda + miolo_, desc="E3 – econômico: só canhões, mínimo de posições, "
                                                                      "2 canhões em revezamento"))
cands.sort(key=lambda a: a.J)
E3 = min((refinar(a) for a in cands[:4]), key=lambda a: a.J)
print(f"  E3 econômico: {len(E3.pos)} posições de canhão, CUC {E3.mt['cuc']*100:.0f} %, DU {E3.mt['du']*100:.0f} %, "
      f"fora {E3.mt['fora_frac']*100:.0f} %")

estrategia = L.get("estrategia", "economica")
escolhido = {"economica": E3, "canhoes_borda": E1, "misto": E2}[estrategia]
alternativa = E2                       # tem aspersores B (usado nos cenários "só B" e "A+B" do EPANET)
outra = E1 if escolhido is not E1 else E3
print(f"  ESCOLHIDO ({estrategia}): {escolhido.desc}")

# ------------------------------------------------- tempos reais e vento
ef = sum(CFG["irrigacao"]["eficiencia"].values()) / 2
tr = dem["turno_rega_dias"]["base"]
lam_liq = tr * dem["etc_projeto_mm_dia"]
lam_bruta = lam_liq / ef


def finalizar(arr):
    esc = lam_bruta / arr.mt["media"]                   # tempo relativo → horas
    can = [dict(info, t_h=info["t_rel"] * esc) for _, _, info in arr.cont]
    bs = [dict(x=x, y=y, t_h=arr.tB * esc) for x, y in arr.bs]
    mapas = {}
    for vento in (False, True):
        m = np.zeros_like(XX)
        for cn in can:
            st, n = carimbo(A["raio_m"], A["perfil"], cn["setor_ini"], cn["setor_larg"], vento)
            sl, sub = remendo(cn["x"], cn["y"], st, n, A["vazao_m3h"] * cn["t_h"]); m[sl] += sub
        for b in bs:
            sl, sub = contrib_B(b["x"], b["y"], b["t_h"], vento); m[sl] += sub
        mapas[vento] = m
    for cn in can:
        cn["intens_mm_h"] = A["vazao_m3h"] / (math.pi * A["raio_m"] ** 2 * cn["setor_larg"] / 360) * 1000
    vol = sum(A["vazao_m3h"] * cn["t_h"] for cn in can) + sum(B["vazao_m3h"] * b["t_h"] for b in bs)
    return dict(descricao=arr.desc, canhoes=can, aspersores_B=bs,
                metricas_sem_vento=metricas(mapas[False]), metricas_com_vento=metricas(mapas[True]),
                horas_canhao_por_rega=sum(cn["t_h"] for cn in can),
                horas_B_por_rega=bs[0]["t_h"] if bs else 0.0,
                volume_bombeado_por_rega_m3=vol, nota=arr.J), mapas


R1, M1 = finalizar(escolhido)
R2, M2 = finalizar(alternativa)
R3, M3 = finalizar(outra)
res = dict(escolhido=R1, alternativa=R2, alternativa_2=R3, canhao_projeto=A, canhao_ponto_critico=dict(P=Pop, Q=Qop, H=Hop),
           eficiencia_usada=ef, turno_rega_dias=tr, lamina_liquida_mm=lam_liq, lamina_bruta_mm=lam_bruta,
           intensidade_B_mm_h=B["vazao_m3h"] / (math.pi * B["raio_m"] ** 2) * 1000,
           grade_info=dict(x0=float(xs[0]), y0=float(ys[0]), cel=CEL, nx=len(xs), ny=len(ys)))
salvar_json("layout.json", res)
np.save(DADOS / "lamina_sem_vento.npy", M1[False]); np.save(DADOS / "lamina_com_vento.npy", M1[True])
np.save(DADOS / "lamina_alternativa.npy", M2[False])


# ------------------------------------------------- figuras
def figura(m, R, titulo, arq):
    mt = metricas(m)
    fig, ax = plt.subplots(figsize=(9, 8), dpi=130)
    vmax = np.percentile(m[DENTRO], 99)
    im = ax.imshow(np.where(m > 0.5, m, np.nan), origin="lower", cmap="YlGnBu", vmin=0, vmax=vmax, extent=EXT)
    ax.imshow(np.where(DENTRO & (m < L["limiar_seco_frac"] * mt["media"]), 1.0, np.nan), origin="lower",
              cmap="autumn", alpha=0.8, extent=EXT)
    gx, gy = area.exterior.xy; ax.plot(gx, gy, "k-", lw=2, label="área da lavoura")
    cxl, cyl = corrego.xy; ax.plot(cxl, cyl, color="tab:blue", lw=3, label="córrego")
    bx, by = brejo.exterior.xy; ax.fill(bx, by, color="tab:cyan", alpha=0.5, label="brejo (água até junho)")
    for i, cn in enumerate(R["canhoes"]):
        ax.plot(cn["x"], cn["y"], "r^", ms=8)
        ax.annotate(f"A{i+1} {cn['setor_larg']:.0f}°", (cn["x"], cn["y"]), xytext=(3, 3),
                    textcoords="offset points", fontsize=7, color="darkred")
    for b in R["aspersores_B"]:
        ax.plot(b["x"], b["y"], "o", color="purple", ms=4)
    ax.plot([], [], "r^", label="canhão fixo (setor em graus)")
    if R["aspersores_B"]:
        ax.plot([], [], "o", color="purple", label="aspersor B (NY-30)")
    ax.plot([], [], "s", color="red", label=f"área seca (<{int(L['limiar_seco_frac']*100)} % da média)")
    cb = plt.colorbar(im, ax=ax, shrink=0.8); cb.set_label("lâmina por rega (mm)")
    ax.set_title(f"{titulo}\nmédia {mt['media']:.0f} mm · CUC {mt['cuc']*100:.0f} % · DU {mt['du']*100:.0f} % · "
                 f"seca {mt['seca_frac']*100:.1f} % · fora da área {mt['fora_frac']*100:.0f} %", fontsize=9)
    ax.set_xlabel("E (m, SIRGAS 2000 / UTM 23S)"); ax.set_ylabel("N (m)"); ax.set_aspect("equal")
    ax.legend(loc="lower left", fontsize=7); ax.ticklabel_format(useOffset=False, style="plain")
    plt.tight_layout(); plt.savefig(SAIDAS / arq); plt.close()


figura(M1[False], R1, f"Lâmina por rega – {R1['descricao']} – sem vento", "lamina.png")
figura(M1[True], R1, f"Mesmo arranjo com vento de {CFG['clima']['direcao_vento_predominante']} (ESTIMATIVA)",
       "lamina_vento.png")
figura(M2[False], R2, f"Alternativa – {R2['descricao']}", "lamina_alternativa.png")
figura(M3[False], R3, f"Alternativa – {R3['descricao']}", "lamina_alternativa_2.png")

print(f"  rega: turno {tr} dias, lâmina líquida {lam_liq:.0f} mm, bruta {lam_bruta:.0f} mm (eficiência {ef:.0%})")
for nome, R in (("ESCOLHIDO", R1), ("ALTERNATIVA", R2), ("ALTERNATIVA 2", R3)):
    s, v = R["metricas_sem_vento"], R["metricas_com_vento"]
    print(f"  {nome}: {R['descricao']}")
    print(f"    sem vento CUC {s['cuc']*100:.0f} % DU {s['du']*100:.0f} % seca {s['seca_frac']*100:.1f} % "
          f"fora {s['fora_frac']*100:.0f} % | com vento CUC {v['cuc']*100:.0f} % DU {v['du']*100:.0f} % "
          f"fora {v['fora_frac']*100:.0f} %")
    print(f"    {len(R['canhoes'])} canhões ({R['horas_canhao_por_rega']:.1f} h), {len(R['aspersores_B'])} B "
          f"({R['horas_B_por_rega']:.1f} h se todos juntos); bombeado {R['volume_bombeado_por_rega_m3']:.0f} m³/rega")
    print("    setores: " + ", ".join(f"A{i+1} {c_['setor_larg']:.0f}°/{c_['t_h']:.1f}h" for i, c_ in enumerate(R["canhoes"])))
