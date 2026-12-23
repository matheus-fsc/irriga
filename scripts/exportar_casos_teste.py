"""Exporta, a partir da implementação de referência em Python, o PACOTE DE DADOS e os CASOS DE TESTE
usados pelo núcleo em Rust (irriga-rs):

    .venv/bin/python scripts/exportar_casos_teste.py [pasta]

Sem argumento grava em dados/local/ (fora do git), porque são os dados do sítio real. Os casos de teste
versionados usam um sítio FICTÍCIO e são refeitos com scripts/gerar_exemplo.py.

Gera na pasta:
  dados/config.json      – config.yaml inteiro em JSON (o Rust lê só o que precisa)
  dados/geo.json         – lavoura, córrego e brejo em UTM (EPSG 31983), listas de [x, y]
  dados/dem.json         – DEM recortado (transformação afim + valores linha a linha, de cima p/ baixo)
  dados/demanda.json     – lâmina bruta por rega e turno (para a escala do tempo de rega)
  dados/satelite.png + satelite.json – imagem já em UTM (linha 0 = norte) e sua extensão
  casos/hidraulica.json  – Hazen-Williams, sucção, curva da bomba, ponto de operação, raio × pressão
  casos/grade.json       – grade de 1 m e máscara "dentro da lavoura"
  casos/setor.json       – setor automático em vários pontos
  casos/projetos.json    – projetos completos (entrada) + resultados esperados (rede, lâmina, métricas, materiais)
"""
import copy
import json
import math
import sys
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import numpy as np
import rasterio
from PIL import Image

sys.path.insert(0, str(Path(__file__).parent))
import simulador as S  # noqa: E402  (funções de referência: rede, simular, materiais, setor_auto …)
from comum import (CFG, DADOS, SAIDAS, curva_bomba, hazen_williams_J, perdas_succao,  # noqa: E402
                   ponto_operacao_manual)

RAIZ = Path(__file__).resolve().parent.parent
OUT = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else RAIZ / "dados" / "local"
(OUT / "dados").mkdir(parents=True, exist_ok=True)
(OUT / "casos").mkdir(parents=True, exist_ok=True)


def gravar(rel, obj):
    (OUT / rel).write_text(json.dumps(obj, ensure_ascii=False, indent=1, default=float), encoding="utf-8")
    print("  ", rel)


def coords(g):
    return [[float(x), float(y)] for x, y, *_ in g.coords]


# ------------------------------------------------------------------ pacote de dados
gravar("dados/config.json", CFG)
gravar("dados/geo.json", dict(
    epsg=CFG["local"]["epsg_utm"],
    lavoura=coords(S.area.exterior), corrego=coords(S.corrego), brejo=coords(S.brejo.exterior),
    nota="Polígonos fechados (último ponto = primeiro). Coordenadas UTM SIRGAS 2000 23S (m)."))
with rasterio.open(DADOS / "dem_utm.tif") as r:
    t = r.transform; a = r.read(1).astype(float)
    gravar("dados/dem.json", dict(
        transform=[t.a, t.b, t.c, t.d, t.e, t.f], largura=r.width, altura=r.height,
        nota="col = floor((x - c)/a), lin = floor((y - f)/e); valores[lin][col]. Amostragem = pixel mais próximo "
             "(como rasterio.sample). O Python arredonda x e y para metro inteiro ANTES de amostrar (round).",
        valores=[[round(v, 4) for v in linha] for linha in a]))
dem = S.demanda
import csv  # noqa: E402
_cal = [r for r in csv.DictReader(open(SAIDAS / "calendario_rega.csv", encoding="utf-8"))
        if r["plantio"] == dem.get("plantio_projeto", "02-25")]
_fases = {}
for r in _cal:
    _fases.setdefault(r["cenario"], []).append(dict(
        fase=r["fase"], inicio=r["inicio"], dias=int(r["dias"]), kc=float(r["kc_medio"]),
        etc_mm_dia=float(r["etc_mm_dia"]), chuva_ef_mm_dia=float(r["chuva_ef_mm_dia"])))
gravar("dados/demanda.json", dict(turno_rega_dias=dem["turno_rega_dias"]["base"],
                                  etc_projeto_mm_dia=dem["etc_projeto_mm_dia"],
                                  eficiencia_media=S.EF, lamina_bruta_mm=S.LAMINA,
                                  plantio=dem.get("plantio_projeto", "02-25"),
                                  fases=_fases,
                                  nota_fases="saidas/calendario_rega.csv (FAO-56, normais INMET). Necessidade "
                                             "líquida do dia = max(0, etc − chuva_ef). Sem eficiência do sistema."))
img, ext = S.satelite_utm()
Image.fromarray(np.ascontiguousarray(img[::-1])).save(OUT / "dados" / "satelite.png")
gravar("dados/satelite.json", dict(arquivo="satelite.png", extensao_utm=list(map(float, ext)),
                                   pixel_m=0.5, nota=S.ler_json("satelite.json").get(
                                       "nota", "linha 0 = norte. Fonte: Esri World Imagery (© Esri, Maxar, "
                                       "Earthstar Geographics) – uso não comercial; não redistribuir.")))

# ------------------------------------------------------------------ hidráulica
C = CFG["tubos"]["C_hazen"]
hw = [dict(Q_m3h=q, d_mm=d, C=C, J_m_m=hazen_williams_J(q, d)) for q in (2.0, 10.0, 18.6, 30.0) for d in (47, 71, 95)]
suc = [dict(Q_m3h=q, perdas_mca=perdas_succao(q)) for q in (5.0, 15.0, 19.6, 30.0)]
bomba = [dict(Q_m3h=q, H_mca=curva_bomba(q)) for q in (0.0, 10.0, 20.0, 36.0)]
K619 = 20.0 / math.sqrt(35.0)
pontos = []
for dz, tre in ((2.0, [[100.0, 71]]), (3.5, [[60.0, 71], [80.0, 47]]), (0.5, [[10.0, 47]]),
                (5.0, [[200.0, 47]]), (2.6, [[120.0, 95], [40.0, 71], [30.0, 47]])):
    Q, H, P, perd = ponto_operacao_manual(K619, dz, [tuple(t_) for t_ in tre])
    pontos.append(dict(K=K619, desnivel_m=dz, trechos=tre, Q_m3h=Q, H_mca=H, P_mca=P, perdas_mca=perd))
raio = [dict(raio_nominal_m=30.0, pressao_nominal_mca=35.0, expoente=0.3, P_mca=p,
             R_m=30.0 * (max(p, 1e-3) / 35.0) ** 0.3) for p in (15.0, 25.0, 35.0, 45.0)]
gravar("casos/hidraulica.json", dict(
    nota="Tolerâncias: J ±1e-9 relativo; perdas/H ±1e-6; ponto de operação Q ±0,01 m³/h, P ±0,05 mca "
         "(bissecção 80 iterações em [0,01; Qmax−0,01]); perdas da linha × 1,10 (localizadas).",
    hazen_williams=hw, perdas_succao=suc, curva_bomba=bomba, ponto_operacao=pontos, raio_na_pressao=raio))

# ------------------------------------------------------------------ grade e setor
mask = ["".join("1" if v else "0" for v in linha) for linha in S.DENTRO]
gravar("casos/grade.json", dict(
    x0_centro=float(S.xs[0]), y0_centro=float(S.ys[0]), passo_m=1.0, nx=len(S.xs), ny=len(S.ys),
    nota="centros: x = x0_centro + i, y = y0_centro + j; linha j=0 é o SUL (origin='lower'). "
         "dentro[j][i] = ponto do centro dentro da lavoura (shapely.contains_xy). Margem 40 m além do bbox.",
    dentro=mask, n_dentro=int(S.DENTRO.sum())))
rng = np.random.default_rng(1)
x0, y0, x1, y1 = S.area.bounds
setores = []
for p in S.abrir_projeto(S.ARQ_ATUAL)["canhoes"]:
    for R in (26.0, 28.4, 30.0):
        xr, yr, Rr = round(p["x"] * 2), round(p["y"] * 2), round(R * 2)
        ini, larg = S.setor_auto(xr, yr, Rr, 180)
        setores.append(dict(xr=xr, yr=yr, Rr=Rr, angmin=180, ini=float(ini), larg=float(larg)))
for _ in range(40):
    x, y = rng.uniform(x0 - 10, x1 + 10), rng.uniform(y0 - 10, y1 + 10)
    xr, yr, Rr = round(x * 2), round(y * 2), round(rng.uniform(15, 45) * 2)
    for am in (180, 360):
        ini, larg = S.setor_auto(xr, yr, Rr, am)
        setores.append(dict(xr=xr, yr=yr, Rr=Rr, angmin=am, ini=float(ini), larg=float(larg)))
gravar("casos/setor.json", dict(
    nota="Entradas já arredondadas: xr = round(2x), yr = round(2y), Rr = round(2R) (meio metro). Ver "
         "scripts/simulador.py:setor_auto. Ângulos em graus, 0 = leste, anti-horário.", casos=setores))


# ------------------------------------------------------------------ projetos completos
def caso(nome, proj, vento):
    pts, tre, hid, mapa, mt = S.simular(proj, vento)
    L50, L75, itens = S.materiais(proj, tre)
    d = mapa[S.DENTRO]
    return dict(
        nome=nome, vento=vento, projeto=proj,
        esperado=dict(
            canhoes=[dict(Q_m3h=h["Q"], H_mca=h["H"], P_mca=h["P"], R_m=h["R"], setor_ini=float(h["ini"]),
                          setor_larg=float(h["larg"]), t_h=h["t_h"]) for h in hid],
            trechos=[dict(i=t_["i"], j=t_["j"], L_m=t_["L"], L75_m=t_["L75"]) for t_ in tre],
            metricas={k: float(v) for k, v in mt.items()},
            lamina=dict(media_dentro_mm=float(d.mean()), max_mm=float(mapa.max()), soma_total=float(mapa.sum())),
            cano_50_m=L50, cano_75_m=L75,
            materiais=[dict(item=n, quantidade=q, preco_unit=p, total=q * p, obs=o) for n, q, p, o in itens],
            total_R=sum(q * p for _, q, p, _ in itens),
            total_sem_opcionais_R=sum(q * p for n, q, p, _ in itens if "opcional" not in n)))


atual = S.abrir_projeto(S.ARQ_ATUAL)
p20 = copy.deepcopy(atual); p20["P_alvo"] = 20.0; p20["fixo_por_posicao"] = True; p20["nome"] = "teste P20 fixo"
misto = copy.deepcopy(atual); misto["nome"] = "teste modelos mistos + setor manual"
nomes = [m["nome"] for m in misto["catalogo"]]
misto["canhoes"][2]["modelo"] = nomes[3]            # NY-30 (giro completo)
misto["canhoes"][4]["modelo"] = nomes[1]            # Phelps 9.000 L/h
misto["canhoes"][6]["setor_auto"] = False; misto["canhoes"][6]["ini"] = 45.0; misto["canhoes"][6]["larg"] = 270.0
poucos = copy.deepcopy(atual); poucos["canhoes"] = poucos["canhoes"][:3]; poucos["nome"] = "teste 3 canhões"
vazio = copy.deepcopy(atual); vazio["canhoes"] = []; vazio["nome"] = "teste vazio"
casos_ = [caso("atual", atual, False), caso("atual com vento", atual, True), caso("P20 fixo", p20, False),
          caso("misto", misto, False), caso("3 canhões", poucos, False)]
pts, tre, hid, mapa, mt = S.simular(vazio, False)
gravar("casos/projetos.json", dict(
    nota="Referência: scripts/simulador.py (simular, rede, materiais). Tolerâncias sugeridas: P ±0,05 mca, Q ±0,02, "
         "R ±0,05 m, t_h ±0,02 h, setor exato, L ±0,01 m, CUC/DU/seca/fora ±0,005 (fração), materiais exatos. "
         "O mapa em Python é float32.",
    casos=casos_, vazio=dict(projeto=vazio, metricas={k: float(v) for k, v in mt.items()})))
print("ok")
