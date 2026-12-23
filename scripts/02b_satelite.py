"""Baixa UMA VEZ a imagem de satélite (Esri World Imagery) em volta da lavoura e guarda no projeto.

Por quê: nessa região a Esri só tem imagem até o zoom 18 (~0,57 m/pixel). Acima disso o servidor
devolve "Map data not yet available". Guardando o zoom 18 localmente, o mapa e o simulador funcionam
sem internet e, ao aproximar, ampliam a imagem boa em vez de mostrar o quadro cinza.

Saídas: dados/satelite/z18_X_Y.jpg (quadros), dados/satelite_z18.jpg (mosaico) e dados/satelite.json (limites)
Uso: imagem © Esri, Maxar, Earthstar Geographics – uso pessoal/consulta; citar a fonte.
"""
import math
import time
import urllib.request

import geopandas as gpd
from PIL import Image

from comum import DADOS, EPSG, salvar_json

Z = 18
URL = "https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}"
area = gpd.read_file(DADOS / "geometria.gpkg", layer="area")
lon0, lat0, lon1, lat1 = area.to_crs(EPSG).buffer(150).to_crs(4326).total_bounds


def tile_xy(lon, lat, z):
    n = 2 ** z
    x = int((lon + 180) / 360 * n)
    la = math.radians(lat)
    y = int((1 - math.log(math.tan(la) + 1 / math.cos(la)) / math.pi) / 2 * n)
    return x, y


def tile_lonlat(x, y, z):
    """Canto noroeste do quadro."""
    n = 2 ** z
    lon = x / n * 360 - 180
    lat = math.degrees(math.atan(math.sinh(math.pi * (1 - 2 * y / n))))
    return lon, lat


xa, ya = tile_xy(lon0, lat1, Z)     # noroeste
xb, yb = tile_xy(lon1, lat0, Z)     # sudeste
pasta = DADOS / "satelite"; pasta.mkdir(exist_ok=True)
mosaico = Image.new("RGB", ((xb - xa + 1) * 256, (yb - ya + 1) * 256))
for x in range(xa, xb + 1):
    for y in range(ya, yb + 1):
        arq = pasta / f"z{Z}_{x}_{y}.jpg"
        if not arq.exists():                          # baixa só o que falta
            req = urllib.request.Request(URL.format(z=Z, x=x, y=y), headers={"User-Agent": "Mozilla/5.0"})
            arq.write_bytes(urllib.request.urlopen(req, timeout=30).read())
            time.sleep(0.2)                           # gentil com o servidor
        mosaico.paste(Image.open(arq).convert("RGB"), ((x - xa) * 256, (y - ya) * 256))
mosaico.save(DADOS / "satelite_z18.jpg", quality=90)
oeste, norte = tile_lonlat(xa, ya, Z)
leste, sul = tile_lonlat(xb + 1, yb + 1, Z)
salvar_json("satelite.json", dict(arquivo="satelite_z18.jpg", zoom=Z, sul=sul, oeste=oeste, norte=norte, leste=leste,
                                  largura_px=mosaico.width, altura_px=mosaico.height,
                                  fonte="Esri World Imagery (© Esri, Maxar, Earthstar Geographics)"))
print(f"SATÉLITE: {(xb-xa+1)*(yb-ya+1)} quadros z{Z} → dados/satelite_z18.jpg ({mosaico.width}×{mosaico.height} px)")
