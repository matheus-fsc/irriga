"""ETAPA 1 – Lê o KML (sem alterar), converte para SIRGAS 2000 / UTM 23S e confere a área.

Saídas: dados/geometria.gpkg (camadas area, corrego, brejo) e dados/area.json
"""
import math
import shutil

import geopandas as gpd
from pyproj import Geod
from shapely.geometry import LineString, Polygon

from comum import CFG, DADOS, EPSG, fmt, ler_kml, salvar_json

orig = CFG["arquivos"]["kml_original"]
shutil.copy2(orig, DADOS / "kml_original_copia.kml")   # cópia de trabalho; o original fica intacto

area = corrego = brejo = brejo_area = None
trechos_corrego = []
for nome, tipo, pts in ler_kml(orig):
    n = nome.lower()
    if tipo == "Polygon" and "irriga" in n:
        area = Polygon(pts)
    elif tipo == "LineString" and "corrego" in n.replace("ó", "o"):
        trechos_corrego.append(pts)            # antigo + atualizado = um córrego só (o novo estende o antigo)
    elif tipo == "Polygon" and "brejo" in n:
        brejo_area = Polygon(pts)              # brejo com água até junho [INFORMADO]
    elif tipo == "Polygon" and "chuva" in n:
        brejo = Polygon(pts).centroid          # ponto de captação de época de chuva

# junta os trechos do córrego numa linha só (liga pontas que estejam a menos de ~5 m)
from shapely.ops import linemerge
corrego = linemerge([LineString(t) for t in trechos_corrego])
if corrego.geom_type != "LineString":           # pontas não coincidem exatamente: liga pela ponta mais próxima
    lin = [list(t) for t in trechos_corrego]
    base = lin.pop(0)
    while lin:
        opcoes = []
        for i, t in enumerate(lin):
            for b_inv in (False, True):          # inverter a linha já montada?
                for t_inv in (False, True):      # inverter o trecho novo?
                    bb = base[::-1] if b_inv else base
                    tt = t[::-1] if t_inv else t
                    opcoes.append((math.dist(bb[-1][:2], tt[0][:2]), i, bb, tt))
        _, i, bb, tt = min(opcoes, key=lambda o: o[0])
        lin.pop(i)
        base = bb + tt
    corrego = LineString(base)

geo = gpd.GeoDataFrame(
    {"nome": ["area", "corrego", "brejo", "brejo_area"]}, geometry=[area, corrego, brejo, brejo_area], crs=4326
)

# Área "verdadeira" no elipsoide (é o que o Google Earth mostra)
geod = Geod(ellps="GRS80")
a_geod, p_geod = geod.geometry_area_perimeter(area)
a_geod = abs(a_geod)

utm = geo.to_crs(EPSG)
A = utm.geometry[0]
for i, nome in enumerate(utm["nome"]):
    utm.iloc[[i]].to_file(DADOS / "geometria.gpkg", layer=nome, driver="GPKG")

ge = CFG["local"]["area_google_earth_m2"]
res = {
    "area_utm_m2": A.area,
    "perimetro_utm_m": A.length,
    "area_geodesica_m2": a_geod,
    "perimetro_geodesico_m": p_geod,
    "area_google_earth_m2": ge,
    "dif_utm_vs_ge_pct": 100 * (A.area - ge) / ge,
    "dif_geod_vs_ge_pct": 100 * (a_geod - ge) / ge,
    "largura_x_m": A.bounds[2] - A.bounds[0],
    "altura_y_m": A.bounds[3] - A.bounds[1],
    "dist_corrego_area_m": utm.geometry[1].distance(A),
    "dist_brejo_borda_m": utm.geometry[2].distance(A.exterior),
    "brejo_area_m2": utm.geometry[3].area,
    "dist_brejo_area_lavoura_m": utm.geometry[3].distance(A),
}
salvar_json("area.json", res)

print("ETAPA 1 – ÁREA")
print(f"  área UTM 23S    : {fmt(A.area,0)} m²  (perímetro {fmt(A.length,0)} m)")
print(f"  área geodésica  : {fmt(a_geod,0)} m²  (perímetro {fmt(p_geod,0)} m)")
print(f"  Google Earth    : {fmt(ge,0)} m²  → diferença UTM {fmt(res['dif_utm_vs_ge_pct'],2)} %, "
      f"geodésica {fmt(res['dif_geod_vs_ge_pct'],2)} %")
print("  (a UTM distorce um pouco longe do meridiano central -45°; para irrigação a diferença é desprezível)")
