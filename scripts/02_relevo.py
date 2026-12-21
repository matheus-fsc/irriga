"""ETAPA 2 – Relevo: baixa só um recorte do Copernicus DEM 30 m, reprojeta para UTM 23S
e gera curvas de nível de 1 m.

AVISO: cada pixel tem 30 × 30 m = 900 m². A lavoura (1,45 ha) cabe em ~16 pixels.
O DEM é de SUPERFÍCIE (pega topo de árvores/casas) e tem erro vertical de alguns metros.
Serve para tendência geral (para onde o terreno cai), não para cota exata de cada aspersor.

Saídas: dados/dem_utm.tif, dados/curvas.geojson, dados/relevo.json
"""
import geopandas as gpd
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
import rasterio
from rasterio.warp import Resampling, calculate_default_transform, reproject, transform_bounds
from rasterio.windows import from_bounds
from shapely.geometry import LineString

from comum import CFG, DADOS, EPSG, salvar_json

r = CFG["relevo"]
area = gpd.read_file(DADOS / "geometria.gpkg", layer="area").geometry[0]
corrego = gpd.read_file(DADOS / "geometria.gpkg", layer="corrego").geometry[0]

# recorte em UTM → limites em graus para ler só esse pedaço do arquivo remoto (COG)
xmin, ymin, xmax, ymax = area.buffer(r["margem_m"]).bounds
lon0, lat0, lon1, lat1 = transform_bounds(EPSG, 4326, xmin, ymin, xmax, ymax)

with rasterio.open("/vsicurl/" + r["url_dem"]) as src:
    win = from_bounds(lon0, lat0, lon1, lat1, src.transform).round_offsets().round_lengths()
    z_geo = src.read(1, window=win).astype("float32")
    t_geo = src.window_transform(win)
    crs_src = src.crs

# guarda o recorte original (30 m) em graus
with rasterio.open(DADOS / "dem_recorte_original.tif", "w", driver="GTiff", height=z_geo.shape[0],
                   width=z_geo.shape[1], count=1, dtype="float32", crs=crs_src, transform=t_geo) as d:
    d.write(z_geo, 1)

# reprojeção para UTM com pixel de 5 m (bilinear: só suaviza, não inventa detalhe)
res = r["resolucao_saida_m"]
w = int((xmax - xmin) / res); h = int((ymax - ymin) / res)
from rasterio.transform import from_origin
t_utm = from_origin(xmin, ymax, res, res)
z = np.zeros((h, w), dtype="float32")
reproject(z_geo, z, src_transform=t_geo, src_crs=crs_src, dst_transform=t_utm,
          dst_crs=f"EPSG:{EPSG}", resampling=Resampling.bilinear)
with rasterio.open(DADOS / "dem_utm.tif", "w", driver="GTiff", height=h, width=w, count=1,
                   dtype="float32", crs=f"EPSG:{EPSG}", transform=t_utm) as d:
    d.write(z, 1)


def cota(x, y):
    """Cota interpolada (bilinear) num ponto UTM."""
    c = (x - xmin) / res - 0.5
    l = (ymax - y) / res - 0.5
    c0, l0 = int(c), int(l)
    fc, fl = c - c0, l - l0
    q = z[l0:l0 + 2, c0:c0 + 2]
    return float(q[0, 0] * (1 - fc) * (1 - fl) + q[0, 1] * fc * (1 - fl)
                 + q[1, 0] * (1 - fc) * fl + q[1, 1] * fc * fl)


# curvas de nível
xs = xmin + res * (np.arange(w) + 0.5)
ys = ymax - res * (np.arange(h) + 0.5)
niveis = np.arange(np.floor(z.min()), np.ceil(z.max()) + 1, r["intervalo_curvas_m"])
cs = plt.contour(xs, ys, z, levels=niveis)
linhas, cotas = [], []
for nivel, segs in zip(cs.levels, cs.allsegs):
    for s in segs:
        if len(s) > 2:
            linhas.append(LineString(s)); cotas.append(float(nivel))
plt.close()
curvas = gpd.GeoDataFrame({"cota_m": cotas}, geometry=linhas, crs=EPSG)
curvas.to_file(DADOS / "curvas.geojson", driver="GeoJSON")

# estatísticas dentro da área (amostra a cada 2 m)
pts = []
bx0, by0, bx1, by1 = area.bounds
from shapely.geometry import Point
for xx in np.arange(bx0, bx1, 2):
    for yy in np.arange(by0, by1, 2):
        if area.contains(Point(xx, yy)):
            pts.append((xx, yy, cota(xx, yy)))
zz = np.array([p[2] for p in pts])
alto = max(pts, key=lambda p: p[2]); baixo = min(pts, key=lambda p: p[2])

# trecho do córrego mais perto da área (onde a bomba ficaria)
from shapely.ops import nearest_points
p_corr, p_borda = nearest_points(corrego, area.exterior)
z_borda = cota(p_borda.x, p_borda.y)

info = {
    "z_min": float(zz.min()), "z_mediana": float(np.median(zz)), "z_max": float(zz.max()),
    "ponto_alto": [alto[0], alto[1]], "ponto_baixo": [baixo[0], baixo[1]],
    "pixels_30m_na_area": area.area / 900,
    "z_borda_entrada": z_borda,
    # cotas da captação pelo que o produtor informou (o DEM não enxerga o córrego)
    "z_bomba": z_borda - r["subida_bomba_lavoura_m"],
    "z_agua": z_borda - r["subida_bomba_lavoura_m"] - r["altura_succao_m"],
    "ponto_bomba": [p_corr.x, p_corr.y],
    "ponto_entrada": [p_borda.x, p_borda.y],
    "dem_origem": "Copernicus DEM GLO-30",
}
salvar_json("relevo.json", info)
print("ETAPA 2 – RELEVO (Copernicus DEM 30 m)")
print(f"  na área: mín {zz.min():.1f}  mediana {np.median(zz):.1f}  máx {zz.max():.1f} m")
print(f"  a área cabe em ~{area.area/900:.0f} pixels de 30 m → RESOLUÇÃO BAIXA, erro de vários metros")
print(f"  bomba (estimada) {info['z_bomba']:.1f} m; água {info['z_agua']:.1f} m; {len(curvas)} trechos de curva")
