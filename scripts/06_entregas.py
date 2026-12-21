"""ENTREGAS – mapa.html (interativo), projeto.kml (Google Earth) e materiais.csv.

O mapa abre no navegador. Por padrão NÃO carrega fundo de satélite (nada é pedido a terceiros);
a camada "Satélite (Esri)" pode ser ligada no seletor de camadas – aí o navegador baixa as imagens da Esri.
"""
import base64
import csv
import io
import math
from collections import Counter

import folium
import geopandas as gpd
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import networkx as nx
import numpy as np
from pyproj import Transformer
from shapely.geometry import LineString, Point, Polygon

from comum import CFG, DADOS, EPSG, SAIDAS, ler_json, raio_na_pressao

A, B, T, PR = CFG["aspersor_A"], CFG["aspersor_B"], CFG["tubos"], CFG["precos"]
GEO = DADOS / "geometria.gpkg"
area = gpd.read_file(GEO, layer="area").geometry[0]
corrego = gpd.read_file(GEO, layer="corrego").geometry[0]
brejo = gpd.read_file(GEO, layer="brejo_area").geometry[0]
curvas = gpd.read_file(DADOS / "curvas.geojson")
lay, hid, rede = ler_json("layout.json"), ler_json("hidraulica.json"), ler_json("rede.json")
esc = lay["escolhido"]; D = hid["diametro_escolhido"]
paraLL = Transformer.from_crs(EPSG, 4326, always_xy=True).transform


def ll(x, y):
    lon, lat = paraLL(x, y)
    return lat, lon


def circulo(x, y, R, ini=0.0, larg=360.0, n=72):
    """Polígono do raio molhado (círculo ou setor) em UTM."""
    if larg >= 359.9:
        return Point(x, y).buffer(R, 64)
    angs = np.linspace(ini, ini + larg, n)
    return Polygon([(x, y)] + [(x + R * math.cos(math.radians(a)), y + R * math.sin(math.radians(a))) for a in angs])


# raio real de cada canhão na pressão do EPANET
pc = hid["por_canhao"]
for i, cn in enumerate(esc["canhoes"]):
    p = pc[f"A{i+1}"]
    cn["P"] = p["P"]; cn["Q"] = p["Q"]; cn["R"] = raio_na_pressao(A, p["P"])

# ===================================================================== mapa.html
cen = ll(area.centroid.x, area.centroid.y)
m = folium.Map(location=cen, zoom_start=18, tiles=None, control_scale=True, max_zoom=22)
# satélite LOCAL (baixado uma vez por 02b_satelite.py) – funciona sem internet e não "piora" ao aproximar
sat = ler_json("satelite.json")
img64 = base64.b64encode((DADOS / sat["arquivo"]).read_bytes()).decode()
folium.raster_layers.ImageOverlay("data:image/jpeg;base64," + img64,
                                  bounds=[[sat["sul"], sat["oeste"]], [sat["norte"], sat["leste"]]],
                                  name="Satélite (Esri z18, guardado no projeto)", opacity=1.0,
                                  attr=sat["fonte"]).add_to(m)
m.options["maxZoom"] = 22

# lâmina como imagem sobreposta
lam = np.load(DADOS / "lamina_sem_vento.npy"); g = lay["grade_info"]
fig = plt.figure(figsize=(g["nx"] / 100, g["ny"] / 100), dpi=100)
ax = fig.add_axes([0, 0, 1, 1]); ax.axis("off")
ax.imshow(np.where(lam > 1, lam, np.nan), origin="lower", cmap="YlGnBu", vmin=0, vmax=np.nanpercentile(lam[lam > 1], 99))
buf = io.BytesIO(); fig.savefig(buf, format="png", transparent=True); plt.close(fig)
x0, y0 = g["x0"] - g["cel"] / 2, g["y0"] - g["cel"] / 2
x1, y1 = x0 + g["nx"] * g["cel"], y0 + g["ny"] * g["cel"]
s, w_ = ll(x0, y0); n_, e = ll(x1, y1)
folium.raster_layers.ImageOverlay("data:image/png;base64," + base64.b64encode(buf.getvalue()).decode(),
                                  bounds=[[s, w_], [n_, e]], opacity=0.75, name="Lâmina por rega (mm)").add_to(m)

fg = folium.FeatureGroup(name="Área, córrego e brejo").add_to(m)
folium.Polygon([ll(*c) for c in area.exterior.coords], color="black", weight=3, fill=False,
               tooltip=f"Lavoura {area.area:,.0f} m²".replace(",", ".")).add_to(fg)
folium.PolyLine([ll(*c[:2]) for c in corrego.coords], color="#1f77b4", weight=5, tooltip="Córrego (captação o ano todo)").add_to(fg)
folium.Polygon([ll(*c) for c in brejo.exterior.coords], color="#17becf", fill=True, fill_opacity=0.4,
               tooltip="Brejo – água até junho (captação alternativa / zona sensível)").add_to(fg)

fg = folium.FeatureGroup(name="Curvas de nível (1 m, DEM 30 m – baixa resolução)", show=False).add_to(m)
recorte = area.buffer(80)
for _, r in curvas.iterrows():
    gg = r.geometry.intersection(recorte)
    for parte in getattr(gg, "geoms", [gg]):
        if parte.is_empty or parte.geom_type != "LineString":
            continue
        folium.PolyLine([ll(*c[:2]) for c in parte.coords], color="#8c564b", weight=1, tooltip=f"{r.cota_m:.0f} m").add_to(fg)

fg = folium.FeatureGroup(name="Tubos").add_to(m)
for t in rede["tubos"]:
    a, b = rede["nos"][t["a"]], rede["nos"][t["b"]]
    cor = "#d62728" if t["tipo"] == "principal" else "#9467bd"
    folium.PolyLine([ll(a["x"], a["y"]), ll(b["x"], b["y"])], color=cor, weight=5 if t["tipo"] == "principal" else 3,
                    tooltip=f"PVC {t['D']} mm – {t['L']:.0f} m ({'linha principal' if t['tipo']=='principal' else 'ramal dos B'})").add_to(fg)
bo = hid["bomba"]
folium.Marker(ll(bo["x"], bo["y"]), icon=folium.Icon(color="red", icon="tint"),
              tooltip=f"Bomba Buffalo – {bo['z']:.0f} m (sucção 1,5 m)").add_to(fg)

fg = folium.FeatureGroup(name="Canhões (raio molhado real)").add_to(m)
for i, cn in enumerate(esc["canhoes"]):
    pol = circulo(cn["x"], cn["y"], cn["R"], cn["setor_ini"], cn["setor_larg"])
    folium.Polygon([ll(*c) for c in pol.exterior.coords], color="red", weight=1, fill=True, fill_opacity=0.08).add_to(fg)
    folium.CircleMarker(ll(cn["x"], cn["y"]), radius=6, color="darkred", fill=True, fill_opacity=1,
                        tooltip=(f"A{i+1}: canhão fixo, setor {cn['setor_larg']:.0f}°, {cn['P']:.1f} mca, "
                                 f"{cn['Q']:.1f} m³/h, raio {cn['R']:.1f} m, {cn['t_h']:.1f} h por rega")).add_to(fg)
fg = folium.FeatureGroup(name="Aspersores B (NY-30)").add_to(m)
grupos = {n: k + 1 for k, gr in enumerate(hid["resumo"][D].get("grupos_B") or []) for n in gr["abertos"]}
for j, b in enumerate(esc["aspersores_B"]):
    folium.Circle(ll(b["x"], b["y"]), radius=B["raio_m"], color="purple", weight=1, fill=True, fill_opacity=0.05).add_to(fg)
    folium.CircleMarker(ll(b["x"], b["y"]), radius=3, color="purple", fill=True, fill_opacity=1,
                        tooltip=f"B{j+1}: NY-30, grupo {grupos.get(f'B{j+1}', '?')}, {b['t_h']:.1f} h por rega").add_to(fg)
folium.LayerControl(collapsed=False).add_to(m)
m.get_root().html.add_child(folium.Element(
    "<div style='position:fixed;bottom:10px;left:10px;z-index:9999;background:white;padding:6px 10px;"
    "font:12px sans-serif;border:1px solid #999'>Projeto de irrigação – milho. Linha vermelha = principal PVC "
    f"{D} mm; roxa = ramais 50 mm. Passe o mouse para ver dados. Satélite: © Esri, Maxar (zoom 18, guardado).</div>"))
m.save(str(SAIDAS / "mapa.html"))

# ===================================================================== projeto.kml
def kcoord(geom):
    return " ".join(f"{paraLL(x, y)[0]:.7f},{paraLL(x, y)[1]:.7f},0" for x, y in [c[:2] for c in geom.coords])


def pm_linha(nome, geom, cor, larg, desc=""):
    return (f"<Placemark><name>{nome}</name><description>{desc}</description><Style><LineStyle><color>{cor}</color>"
            f"<width>{larg}</width></LineStyle></Style><LineString><tessellate>1</tessellate><coordinates>"
            f"{kcoord(geom)}</coordinates></LineString></Placemark>")


def pm_pol(nome, pol, cor_linha, cor_fundo, desc=""):
    return (f"<Placemark><name>{nome}</name><description>{desc}</description><Style><LineStyle><color>{cor_linha}"
            f"</color><width>1.5</width></LineStyle><PolyStyle><color>{cor_fundo}</color></PolyStyle></Style><Polygon>"
            f"<outerBoundaryIs><LinearRing><coordinates>{kcoord(pol.exterior)}</coordinates></LinearRing></outerBoundaryIs>"
            f"</Polygon></Placemark>")


def pm_ponto(nome, x, y, desc="", icone="http://maps.google.com/mapfiles/kml/paddle/red-circle.png"):
    lon, lat = paraLL(x, y)
    return (f"<Placemark><name>{nome}</name><description>{desc}</description><Style><IconStyle><Icon><href>{icone}"
            f"</href></Icon></IconStyle></Style><Point><coordinates>{lon:.7f},{lat:.7f},0</coordinates></Point></Placemark>")


k = ['<?xml version="1.0" encoding="UTF-8"?>', '<kml xmlns="http://www.opengis.net/kml/2.2"><Document>',
     "<name>Projeto de irrigação – milho</name>"]
k += ["<Folder><name>Área e água</name>", pm_pol("Lavoura", area, "ff000000", "00ffffff", f"{area.area:.0f} m²"),
      pm_linha("Córrego (antigo + atualizado)", corrego, "ffb4771f", 4), pm_pol("Brejo – água até junho", brejo, "ffcfbe17", "66cfbe17"),
      "</Folder>"]
k += ["<Folder><name>Tubos</name>"]
for t in rede["tubos"]:
    a, b = rede["nos"][t["a"]], rede["nos"][t["b"]]
    k.append(pm_linha(f"PVC {t['D']} mm – {t['L']:.0f} m", LineString([(a["x"], a["y"]), (b["x"], b["y"])]),
                      "ff2827d6" if t["tipo"] == "principal" else "ffbd6794", 4 if t["tipo"] == "principal" else 2, t["tipo"]))
k += ["</Folder>", "<Folder><name>Bomba</name>", pm_ponto("Bomba Buffalo", bo["x"], bo["y"], "sucção 1,5 m; válvula de pé + crivo"),
      "</Folder>", "<Folder><name>Canhões</name>"]
for i, cn in enumerate(esc["canhoes"]):
    d = f"setor {cn['setor_larg']:.0f}°, {cn['P']:.1f} mca, {cn['Q']:.1f} m³/h, raio {cn['R']:.1f} m, {cn['t_h']:.1f} h por rega"
    k.append(pm_ponto(f"A{i+1}", cn["x"], cn["y"], d))
    k.append(pm_pol(f"A{i+1} – área molhada", circulo(cn["x"], cn["y"], cn["R"], cn["setor_ini"], cn["setor_larg"]),
                    "ff0000ff", "220000ff", d))
k += ["</Folder>", "<Folder><name>Aspersores B (NY-30)</name>"]
for j, b in enumerate(esc["aspersores_B"]):
    k.append(pm_ponto(f"B{j+1}", b["x"], b["y"], f"grupo {grupos.get(f'B{j+1}', '?')}, {b['t_h']:.1f} h por rega",
                      "http://maps.google.com/mapfiles/kml/paddle/purple-circle.png"))
    k.append(pm_pol(f"B{j+1} – área molhada", circulo(b["x"], b["y"], B["raio_m"]), "ffbd6794", "11bd6794"))
k += ["</Folder></Document></kml>"]
(SAIDAS / "projeto.kml").write_text("\n".join(k), encoding="utf-8")

# ===================================================================== materiais.csv
Gt = nx.Graph()
for t in rede["tubos"]:
    Gt.add_edge(t["a"], t["b"], **t)
L_main = sum(t["L"] for t in rede["tubos"] if t["tipo"] == "principal")
L_B = sum(t["L"] for t in rede["tubos"] if t["tipo"] == "ramal_B")
pn = hid["checagens"]["pn_recomendada"] or 80
exist50 = T.get("existentes", {}).get("50", 0)
nA, nB = len(esc["canhoes"]), len(esc["aspersores_B"])
n_grupos = len(hid["resumo"][D].get("grupos_B") or [])
# tês: cada nó da principal com 2+ tubos precisa de tê(s) para a saída/derivação
tes75 = sum(max(0, Gt.degree(n) - 1) for n in Gt.nodes if n.startswith("A") or n == "BOMBA")
joelhos75 = sum(1 for n in Gt.nodes if n.startswith("A") and Gt.degree(n) == 1)
tes50 = sum(1 for n in Gt.nodes if n.startswith("B") and Gt.degree(n) >= 2) + \
    sum(max(0, Gt.degree(n) - 2) for n in Gt.nodes if n.startswith("B"))
barras_main = math.ceil(L_main / 6)
barras_B = max(0, math.ceil((L_B - exist50) / 6))
FONTE_ML = "Mercado Livre 21/12/2026"
itens = [
    ("Tubos", f"Tubo PVC irrigação DN{D} PN{pn} – barra 6 m (linha principal, {L_main:.0f} m)", barras_main, "barra",
     T["opcoes"][D][f"preco_pn{pn}"], FONTE_ML if pn == 40 else "ESTIMATIVA (entre PN40 e PN80 do ML)"),
    ("Tubos", f"Tubo PVC irrigação DN50 – ramais dos B ({L_B:.0f} m; usa os {exist50} m que vocês já têm)", barras_B,
     "barra", T["opcoes"]["50"]["preco_pn60"], "ESTIMATIVA"),
    ("Tubos", f"Tubo PVC DN75 para sucção ({CFG['succao']['comprimento_m']:.0f} m) – ou mangote de sucção 2½\"", 1, "barra",
     T["opcoes"]["75"]["preco_pn60"], "ESTIMATIVA"),
    ("Conexões", f"Tê soldável irrigação {D} mm (saídas dos hidrantes e derivações)", tes75, "un", PR["te_75"], FONTE_ML),
    ("Conexões", f"Joelho/curva 90° {D} mm (fim de linha e mudanças de direção – estimado)", joelhos75 + 6, "un",
     PR["curva_75"], FONTE_ML),
    ("Conexões", f"Tê de redução {D}×50 (entrada dos ramais B)", 1 if nB else 0, "un", PR["te_75"], "ESTIMATIVA"),
    ("Conexões", "Tê soldável 50 mm (saída de cada aspersor B)", tes50 + nB // 2, "un", PR["te_50"], "ESTIMATIVA"),
    ("Conexões", "Adaptador soldável × rosca (bomba, hidrantes, aspersores) – sortido", 4 + nA * 2 + nB, "un",
     PR["adaptador_rosca"], "ESTIMATIVA"),
    ("Conexões", f"Luva de correr {D} mm (reparo/montagem)", 4, "un", PR["luva_correr_75"], FONTE_ML),
    ("Registros", f"Registro de esfera {D} mm – um por canhão (abre/fecha a posição)", nA, "un", PR["registro_esfera_75"], FONTE_ML),
    ("Registros", f"Registro de esfera {D} mm – saída da bomba (fechar DEVAGAR)", 1, "un", PR["registro_esfera_75"], FONTE_ML),
    ("Registros", "Registro de esfera 50 mm – um por grupo de aspersores B", n_grupos, "un", PR["registro_esfera_50"], "ESTIMATIVA"),
    ("Sucção", "Válvula de pé com crivo 2½\" (tipo cebola)", 1, "un", PR["valvula_pe_crivo"], FONTE_ML),
    ("Filtragem", "Filtro de tela 2\" (protege bocais de 4 mm dos NY-30)", 1, "un", PR["filtro_tela"], FONTE_ML),
    ("Proteção", "Válvula de alívio 2\" regulada em ~55 mca (recomendada – golpe de aríete)", 1, "un", PR["valvula_alivio"], FONTE_ML),
    ("Medição", "Manômetro 0-10 bar (saída da bomba + um móvel para testar os hidrantes)", 2, "un", PR["manometro"], "ESTIMATIVA"),
    ("Aspersores", "Canhão Phelps setorial metal 20.000 L/h 30 m (1 já existe)", max(0, nA - 1), "un", PR["canhao_A_extra"], FONTE_ML),
    ("Aspersores", "Tripé para canhão 1½\" (conferir rosca do Phelps)", nA, "un", PR["tripe_canhao"], FONTE_ML),
    ("Aspersores", "Aspersor Agropolo NY-30 bocal 4,0×4,6 (laranja) – kit 10 un", math.ceil(nB / 10), "kit",
     PR["aspersor_B"] * 10, FONTE_ML),
    ("Aspersores", "Haste/tubo de subida 2,5 m + estaca para aspersor B", nB, "un", PR["haste_B"], "ESTIMATIVA"),
]
with open(SAIDAS / "materiais.csv", "w", newline="", encoding="utf-8") as f:
    w = csv.writer(f)
    w.writerow(["grupo", "item", "quantidade", "unidade", "preco_unitario_R$", "total_R$", "fonte_do_preco"])
    tot = 0
    for g_, it, q, u, p, fo in itens:
        if q <= 0:
            continue
        w.writerow([g_, it, q, u, f"{p:.2f}", f"{q*p:.2f}", fo]); tot += q * p
    w.writerow(["", "TOTAL ESTIMADO (sem frete, cola, mão de obra e bomba)", "", "", "", f"{tot:.2f}", "cotar na região"])
print(f"ENTREGAS: mapa.html, projeto.kml, materiais.csv (total estimado R$ {tot:,.0f})".replace(",", "."))
