"""ETAPA 4c – COMO LEVAR ÁGUA ÀS POSIÇÕES DO PROJETO ECONÔMICO COM O CANO QUE JÁ EXISTE.

Para as posições de canhão escolhidas (layout.json → escolhido) procura 1, 2 ou 3 pontos de bomba
na margem do córrego (água o ano todo) e liga cada ponto às posições mais próximas por uma árvore
mínima de cano 50 mm rosqueável (MST). Em cada posição fica um tê + registro (hidrante simples).
Operação: 1 canhão aberto por vez; a bomba e o cano mudam de ponto só quando trocam de "grupo".
Pressão/raio de cada posição pela conta à mão (Hazen-Williams) pelo caminho real no cano.
Saída: dados/ramais.json
"""
import itertools
import math

import geopandas as gpd
import networkx as nx
import numpy as np
import rasterio
from shapely.geometry import Point

from comum import CFG, DADOS, coef_emissor, ler_json, ponto_operacao_manual, raio_na_pressao, salvar_json

A, T, M = CFG["aspersor_A"], CFG["tubos"], CFG["movel"]
G = DADOS / "geometria.gpkg"
area = gpd.read_file(G, layer="area").geometry[0]
cor = gpd.read_file(G, layer="corrego").geometry[0]
dem = rasterio.open(DADOS / "dem_utm.tif")
z = lambda x, y: float(next(dem.sample([(x, y)]))[0])
K = coef_emissor(A); D50 = T["opcoes"]["50"]["d_int_mm"]; FOLGA = T["folga_desenho"]
pos = ler_json("layout.json")["escolhido"]["canhoes"]
P = [(p["x"], p["y"]) for p in pos]
est = [cor.interpolate(s) for s in np.arange(0, cor.length, 8)]
est = [(e.x, e.y) for e in est if e.distance(area) < 50]


def arvore(st, idx):
    g = nx.Graph(); nos = [st] + [P[i] for i in idx]
    for a, b in itertools.combinations(range(len(nos)), 2):
        g.add_edge(a, b, w=math.dist(nos[a], nos[b]))
    return nx.minimum_spanning_tree(g, weight="w"), nos


def avaliar(sts):
    grupos = {k: [] for k in range(len(sts))}
    for i, p in enumerate(P):
        grupos[min(range(len(sts)), key=lambda k: math.dist(sts[k], p))].append(i)
    res, Ltot = [], 0.0
    for k, idx in grupos.items():
        if not idx:
            return None
        t, nos = arvore(sts[k], idx)
        L = t.size(weight="w") * FOLGA; Ltot += L
        if L > M["cano_50_existente_m"]:
            return None
        zb = z(*sts[k]) - 0.5
        dist = nx.single_source_dijkstra_path_length(t, 0, weight="w")
        ps = []
        for j, i in enumerate(idx, start=1):
            dz = z(*P[i]) + A["altura_tubo_subida_m"] - zb
            Q, H, Pr, _ = ponto_operacao_manual(K, dz, [(dist[j] * FOLGA, D50)])
            ps.append(dict(pos=i + 1, L_caminho=dist[j] * FOLGA, P=Pr, Q=Q, R=raio_na_pressao(A, Pr)))
        res.append(dict(bomba=sts[k], posicoes=ps, cano_m=L,
                        trechos=[(nos[a], nos[b]) for a, b in t.edges()]))
    return res, Ltot


melhor = {}
for n in (1, 2, 3):
    best = None
    for sts in itertools.combinations(est, n):
        r = avaliar(sts)
        if r and min(p["P"] for g in r[0] for p in g["posicoes"]) >= M["pressao_minima_aceita_mca"]:
            if best is None or r[1] < best[1]:
                best = r
    melhor[n] = best
    if best:
        Pm = min(p["P"] for g in best[0] for p in g["posicoes"]); Rm = min(p["R"] for g in best[0] for p in g["posicoes"])
        print(f"  {n} ponto(s) de bomba: cano por grupo {[round(g['cano_m']) for g in best[0]]} m "
              f"(máx {M['cano_50_existente_m']}), P mín {Pm:.1f} mca, raio mín {Rm:.1f} m")
    else:
        print(f"  {n} ponto(s) de bomba: impossível com {M['cano_50_existente_m']} m de cano")
salvar_json("ramais.json", {str(k): (v[0] if v else None) for k, v in melhor.items()})


# ---------------------------------------------------------------- linha FIXA a safra toda (compra o que falta)
# Tronco em 75 mm onde a pressão pede; resto em 50 mm rosqueável (168 m já existem).
PR = CFG["precos"]; D75 = T["opcoes"]["75"]["d_int_mm"]
R50 = M["preco_cano_50_rosca_barra"] / 6; R75 = T["opcoes"]["75"]["preco_pn40"] / 6
P_ALVO = M["pressao_alvo_linha_fixa_mca"]


def linha_fixa(sts):
    grupos = {k: [] for k in range(len(sts))}
    for i, p in enumerate(P):
        grupos[min(range(len(sts)), key=lambda k: math.dist(sts[k], p))].append(i)
    if any(not v for v in grupos.values()):
        return None
    out = []
    for k, idx in grupos.items():
        t, nos = arvore(sts[k], idx); zb = z(*sts[k]) - 0.5
        par = nx.predecessor(t, 0)
        caminho = {j: nx.shortest_path(t, 0, j) for j in range(1, len(nos))}
        diam = {tuple(sorted(e)): D50 for e in t.edges()}

        def pressoes():
            r = {}
            for j in caminho:
                c = caminho[j]; tr = [(t[a][b]["w"] * FOLGA, diam[tuple(sorted((a, b)))]) for a, b in zip(c, c[1:])]
                dz = z(*nos[j]) + A["altura_tubo_subida_m"] - zb
                r[j] = ponto_operacao_manual(K, dz, tr)[2]
            return r
        pr = pressoes()
        while min(pr.values()) < P_ALVO:
            j_pior = min(pr, key=pr.get); c = caminho[j_pior]
            # troca para 75 mm o 1º trecho ainda em 50 mm no caminho do pior (de montante p/ jusante)
            e = next((tuple(sorted((a, b))) for a, b in zip(c, c[1:]) if diam[tuple(sorted((a, b)))] == D50), None)
            if e is None:
                return None
            diam[e] = D75; pr = pressoes()
        L50 = sum(t[a][b]["w"] * FOLGA for a, b in t.edges() if diam[tuple(sorted((a, b)))] == D50)
        L75 = sum(t[a][b]["w"] * FOLGA for a, b in t.edges() if diam[tuple(sorted((a, b)))] == D75)
        out.append(dict(bomba=sts[k], posicoes=[dict(pos=idx[j - 1] + 1, P=pr[j], R=raio_na_pressao(A, pr[j]))
                                                 for j in sorted(pr)],
                        L50=L50, L75=L75, trechos=[dict(de=nos[a], para=nos[b], d=diam[tuple(sorted((a, b)))])
                                                   for a, b in t.edges()]))
    L50 = sum(g["L50"] for g in out); L75 = sum(g["L75"] for g in out)
    comprar50 = max(0.0, L50 - M["cano_50_existente_m"])
    custo_tubo = math.ceil(comprar50 / 6) * M["preco_cano_50_rosca_barra"] + math.ceil(L75 / 6) * T["opcoes"]["75"]["preco_pn40"]
    return dict(grupos=out, L50=L50, L75=L75, comprar50=comprar50, custo_tubo=custo_tubo)


fixas = {}
for n in (1, 2):
    best = None
    for sts in itertools.combinations(est, n):
        r = linha_fixa(sts)
        if r and (best is None or r["custo_tubo"] < best["custo_tubo"]):
            best = r
    fixas[n] = best
    print(f"  LINHA FIXA, {n} ponto(s) de bomba: 50 mm {best['L50']:.0f} m (comprar {best['comprar50']:.0f} m) + "
          f"75 mm {best['L75']:.0f} m → tubos R$ {best['custo_tubo']:.0f}; P mín "
          f"{min(p['P'] for g in best['grupos'] for p in g['posicoes']):.1f} mca")
salvar_json("ramais_fixa.json", {str(k): v for k, v in fixas.items()})
