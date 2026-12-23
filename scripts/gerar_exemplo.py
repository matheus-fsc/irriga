"""Gera o sítio FICTÍCIO de exemplo e refaz com ele os dados de demonstração e os casos de teste do Rust.

    .venv/bin/python scripts/gerar_exemplo.py

Nada aqui vem de uma propriedade real: lavoura, córrego, relevo, imagem e posições são inventados.
Saídas: irriga-rs/testes/{dados,casos}/ e exemplos/sitio_exemplo.json
"""
import csv
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import geopandas as gpd
import numpy as np
import rasterio
from PIL import Image, ImageFilter
from pyproj import Transformer
from rasterio.transform import from_origin
from shapely import affinity
from shapely.geometry import LineString, Point, Polygon

RAIZ = Path(__file__).resolve().parent.parent
EPSG, X0, Y0 = 31983, 450000.0, 7780000.0
tmp = Path(tempfile.mkdtemp(prefix="irriga-exemplo-"))
dados, saidas = tmp / "dados", tmp / "saidas"
(dados / "projetos").mkdir(parents=True); saidas.mkdir()


def mover(g):
    return affinity.translate(g, X0, Y0)


# ---------------------------------------------------------------- geometria
base = Polygon([(18, 22), (80, 8), (150, 14), (168, 60), (150, 104), (95, 122), (38, 116), (8, 72)])
base = base.buffer(-12).buffer(12, quad_segs=3)                       # cantos arredondados
k = (15000 / base.area) ** 0.5
area = mover(affinity.scale(base, k, k, origin=(90, 65)))
corrego = mover(LineString([(215, -60), (204, 10), (208, 60), (190, 112), (140, 146), (70, 152), (-20, 172)]))
brejo = mover(Polygon([(70, -40), (110, -46), (122, -28), (98, -16), (74, -20)]))
for nome, g in (("area", area), ("corrego", corrego), ("brejo", brejo.centroid), ("brejo_area", brejo)):
    gpd.GeoDataFrame({"nome": [nome]}, geometry=[g], crs=EPSG).to_file(dados / "geometria.gpkg", layer=nome,
                                                                       driver="GPKG")


# ---------------------------------------------------------------- relevo: morro a oeste, córrego a leste
def cota(x, y):
    dx, dy = x - X0, y - Y0
    return 500 + 0.02 * (210 - dx) + 0.004 * (dy - 60) + np.where(dx < 0, 20 * (1 - np.exp(np.minimum(dx, 0) / 60)), 0)


passo, nx, ny = 10.0, 100, 80
esq, topo = X0 - 500, Y0 + 460
XX, YY = np.meshgrid(esq + (np.arange(nx) + .5) * passo, topo - (np.arange(ny) + .5) * passo)
with rasterio.open(dados / "dem_utm.tif", "w", driver="GTiff", width=nx, height=ny, count=1, dtype="float32",
                   crs=EPSG, transform=from_origin(esq, topo, passo, passo)) as r:
    r.write(cota(XX, YY).astype("float32"), 1)

# ---------------------------------------------------------------- imagem desenhada (não é foto de satélite)
to_ll = Transformer.from_crs(EPSG, 4326, always_xy=True)
oeste, sul = to_ll.transform(X0 - 120, Y0 - 140); leste, norte = to_ll.transform(X0 + 320, Y0 + 260)
rng = np.random.default_rng(7)
h, w = 700, 770
ruido = sum(np.asarray(Image.fromarray(rng.integers(0, 255, (max(2, h // e), max(2, w // e)), dtype=np.uint8))
                       .resize((w, h), Image.BICUBIC), dtype=float) * p for e, p in ((90, .5), (25, .3), (5, .2))) / 255
img = np.array([78, 92, 52]) + (ruido[..., None] - .5) * np.array([80, 60, 50])
Image.fromarray(img.clip(0, 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(1)).save(dados / "fundo.png")
json.dump(dict(arquivo="fundo.png", oeste=oeste, leste=leste, sul=sul, norte=norte,
               nota="linha 0 = norte. Imagem desenhada por scripts/gerar_exemplo.py; não é foto de satélite."),
          open(dados / "satelite.json", "w"))

# ---------------------------------------------------------------- demanda de água (milho, valores de exemplo)
json.dump(dict(plantio_projeto="02-25", etc_projeto_mm_dia=3.46, turno_rega_dias=dict(pessimista=7, base=9, otimista=11)),
          open(dados / "demanda.json", "w"))
anterior = json.load(open(RAIZ / "irriga-rs/testes/dados/demanda.json", encoding="utf-8"))["fases"]
with open(saidas / "calendario_rega.csv", "w", newline="", encoding="utf-8") as f:
    e = csv.writer(f)
    e.writerow(["plantio", "cenario", "fase", "inicio", "dias", "kc_medio", "etc_mm_dia", "chuva_ef_mm_dia"])
    for cen, fases in anterior.items():
        for x in fases:
            e.writerow(["02-25", cen, x["fase"], x["inicio"], x["dias"], x["kc"], x["etc_mm_dia"], x["chuva_ef_mm_dia"]])

# ---------------------------------------------------------------- projeto de exemplo
import yaml  # noqa: E402
cfg = yaml.safe_load(open(RAIZ / "config.exemplo.yaml", encoding="utf-8"))
cat = cfg["catalogo_canhoes"]
# posições ajustadas por busca aleatória com `irriga simular` (uniformidade ~78 %)
pontos = [(X0 + x, Y0 + y) for x, y in (
    (34, 40), (12, 74), (33, 109), (73, 115), (119, 115), (140, 81), (160, 42), (103, 11), (62, 11),
    (54, 76), (96, 82), (119, 47), (79, 45))]
b = corrego.interpolate(corrego.project(Point(X0 + 205, Y0 + 62)))
proj = dict(nome="Sítio de exemplo (fictício)", protegido=True, bomba=[round(b.x, 2), round(b.y, 2)],
            P_alvo=cfg["movel"]["pressao_alvo_linha_fixa_mca"], fixo_por_posicao=False, catalogo=cat,
            canhoes=[dict(x=round(x, 2), y=round(y, 2), modelo=cat[0]["nome"], setor_auto=True, ini=0.0, larg=360.0,
                          travado=False, motivo="") for x, y in pontos])
txt = json.dumps(proj, ensure_ascii=False, indent=1)
(dados / "projetos" / "atual_13_posicoes.json").write_text(txt, encoding="utf-8")
(RAIZ / "exemplos").mkdir(exist_ok=True)
(RAIZ / "exemplos" / "sitio_exemplo.json").write_text(txt + "\n", encoding="utf-8")

amb = dict(os.environ, IRRIGA_CONFIG=str(RAIZ / "config.exemplo.yaml"), IRRIGA_DADOS=str(dados), IRRIGA_SAIDAS=str(saidas))
subprocess.run([sys.executable, str(RAIZ / "scripts/exportar_casos_teste.py"), str(RAIZ / "irriga-rs/testes")],
               check=True, env=amb)
shutil.rmtree(tmp)
print(f"área {area.area:.0f} m², {len(pontos)} canhões")
