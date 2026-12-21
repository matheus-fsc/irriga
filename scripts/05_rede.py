"""ETAPAS 6 a 9 – Rede de tubos, EPANET (wntr) e verificações da bomba.

  * Bomba na margem do córrego, no ponto mais perto da lavoura.
  * Linha principal: árvore de menor comprimento (MST) ligando a bomba a todos os hidrantes de canhão.
    Ramais dos aspersores B: árvore separada em 50 mm (aproveita os 140 m que vocês já têm).
  * Aspersores = EMISSORES do EPANET (vazão depende da pressão: Q = K·√P).
  * Cenários: só A no ponto mais distante, só A no ponto mais alto, só A no mais perto, só B, A+B.
    Para cada diâmetro da linha principal: PVC 50, 75 e 100 mm.
  * Conta à mão (Hazen-Williams) do canhão mais distante, comparada com o EPANET.
  * Verificações: ponto de operação, potência (com perda do motor pela altitude), NPSH, golpe de aríete,
    classe de pressão (PN) dos tubos, horas de bomba por dia e gasolina por rega.

Saídas: saidas/rede.inp (diâmetro escolhido), saidas/rede_<D>mm.inp, saidas/cenarios_epanet.csv,
        saidas/comparacao_tubos.csv, dados/rede.json, dados/hidraulica.json
"""
import csv
import math
import os
import tempfile

import geopandas as gpd
import networkx as nx
import numpy as np
import rasterio
import wntr
from shapely.geometry import Point
from shapely.ops import nearest_points

from comum import (CFG, DADOS, G, SAIDAS, coef_emissor, curva_bomba, hazen_williams_J, ler_json, patm_mca,
                   perdas_succao, ponto_operacao_manual, pvapor_mca, raio_na_pressao, salvar_json, velocidade)

A, B, T, BB = CFG["aspersor_A"], CFG["aspersor_B"], CFG["tubos"], CFG["bomba"]
GEO = DADOS / "geometria.gpkg"
area = gpd.read_file(GEO, layer="area").geometry[0]
corrego = gpd.read_file(GEO, layer="corrego").geometry[0]
rel = ler_json("relevo.json")
lay = ler_json("layout.json")
dem_proj = ler_json("demanda.json")
dem = rasterio.open(DADOS / "dem_utm.tif")
TMP = tempfile.mkdtemp(prefix="irrigacao_epanet_")


def cota(x, y):
    return float(next(dem.sample([(x, y)]))[0])


# ---------------------------------------------------------------- posição da bomba
p_bomba, _ = nearest_points(corrego, area)
z_agua, z_bomba = rel["z_agua"], rel["z_bomba"]


def montar_rede(arranjo, D_main):
    """Devolve grafo da rede (nós com coordenadas/cotas, arestas com comprimento/diâmetro)."""
    Gr = nx.Graph()
    Gr.add_node("BOMBA", x=p_bomba.x, y=p_bomba.y, z=z_bomba, tipo="bomba")
    hid = []
    for i, c in enumerate(arranjo["canhoes"]):
        n = f"A{i+1}"
        Gr.add_node(n, x=c["x"], y=c["y"], z=cota(c["x"], c["y"]), tipo="canhao", setor=c["setor_larg"], t_h=c["t_h"])
        hid.append(n)
    # árvore mínima da linha principal
    K = nx.Graph()
    nos = ["BOMBA"] + hid
    for i, a in enumerate(nos):
        for b in nos[i + 1:]:
            K.add_edge(a, b, w=math.dist((Gr.nodes[a]["x"], Gr.nodes[a]["y"]), (Gr.nodes[b]["x"], Gr.nodes[b]["y"])))
    for a, b, d in nx.minimum_spanning_tree(K, weight="w").edges(data=True):
        Gr.add_edge(a, b, L=d["w"] * T["folga_desenho"], D=D_main, tipo="principal")
    # aspersores B: árvore em 50 mm ligada ao nó mais próximo da principal
    bsn = []
    for j, b in enumerate(arranjo["aspersores_B"]):
        n = f"B{j+1}"
        Gr.add_node(n, x=b["x"], y=b["y"], z=cota(b["x"], b["y"]), tipo="B", t_h=b["t_h"])
        bsn.append(n)
    if bsn:
        K = nx.Graph()
        for i, a in enumerate(bsn):
            for b in bsn[i + 1:]:
                K.add_edge(a, b, w=math.dist((Gr.nodes[a]["x"], Gr.nodes[a]["y"]), (Gr.nodes[b]["x"], Gr.nodes[b]["y"])))
        for a, b, d in nx.minimum_spanning_tree(K, weight="w").edges(data=True):
            Gr.add_edge(a, b, L=d["w"] * T["folga_desenho"], D=T["diametro_ramal_B"], tipo="ramal_B")
        # conexão: par (B, nó principal) mais próximo
        prin = ["BOMBA"] + hid
        a, b = min(((a, b) for a in bsn for b in prin),
                   key=lambda e: math.dist((Gr.nodes[e[0]]["x"], Gr.nodes[e[0]]["y"]), (Gr.nodes[e[1]]["x"], Gr.nodes[e[1]]["y"])))
        Gr.add_edge(a, b, L=math.dist((Gr.nodes[a]["x"], Gr.nodes[a]["y"]), (Gr.nodes[b]["x"], Gr.nodes[b]["y"])) * T["folga_desenho"],
                    D=T["diametro_ramal_B"], tipo="ramal_B")
    return Gr


def modelo_epanet(Gr, abertos):
    """Monta o modelo wntr: reservatório (córrego) → sucção → bomba → rede; emissores só nos abertos."""
    wn = wntr.network.WaterNetworkModel()
    wn.options.hydraulic.inpfile_units = "CMH"
    wn.options.hydraulic.headloss = "H-W"
    wn.options.hydraulic.emitter_exponent = 0.5
    wn.options.time.duration = 0
    wn.add_reservoir("CORREGO", base_head=z_agua, coordinates=(p_bomba.x - 3, p_bomba.y))
    wn.add_junction("SUCCAO", elevation=z_bomba, coordinates=(p_bomba.x - 1, p_bomba.y))
    s = CFG["succao"]
    wn.add_pipe("P_SUCCAO", "CORREGO", "SUCCAO", length=s["comprimento_m"], diameter=s["diametro_mm"] / 1000,
                roughness=T["C_hazen"], minor_loss=s["K_valvula_pe_crivo"] + s["K_curvas"], check_valve=True)
    # curva ESTIMADA: 3 pontos de H = H0(1-(Q/Qmax)²)  (EPANET ajusta exatamente essa forma)
    Qm = BB["Qmax_m3h"] / 3600
    wn.add_curve("CURVA_BUFFALO_ESTIMADA", "HEAD", [(0.0, BB["H0_mca"]), (Qm / 2, curva_bomba(BB["Qmax_m3h"] / 2)),
                                                    (Qm * 0.999, curva_bomba(BB["Qmax_m3h"] * 0.999))])
    for n, d in Gr.nodes(data=True):
        alt = A["altura_tubo_subida_m"] if d["tipo"] == "canhao" else B["altura_tubo_subida_m"] if d["tipo"] == "B" else 0
        nome = "RECALQUE" if n == "BOMBA" else n
        wn.add_junction(nome, elevation=d["z"] + alt, coordinates=(d["x"], d["y"]))
    wn.add_pump("BOMBA", "SUCCAO", "RECALQUE", pump_type="HEAD", pump_parameter="CURVA_BUFFALO_ESTIMADA")
    for k, (a, b, d) in enumerate(Gr.edges(data=True)):
        na = "RECALQUE" if a == "BOMBA" else a; nb = "RECALQUE" if b == "BOMBA" else b
        wn.add_pipe(f"T{k+1}_{d['tipo']}_{d['D']}mm", na, nb, length=d["L"],
                    diameter=T["opcoes"][str(d["D"])]["d_int_mm"] / 1000, roughness=T["C_hazen"],
                    minor_loss=1.0)   # curvas/tês do trecho [ESTIMATIVA]
    for n in abertos:
        asp = A if n.startswith("A") else B
        wn.get_node(n).emitter_coefficient = coef_emissor(asp) / 3600      # m³/s por m^0,5
    return wn


def rodar(wn):
    # a biblioteca do EPANET não abre caminhos com acento ("irrigaçao") → usa pasta temporária do sistema
    r = wntr.sim.EpanetSimulator(wn).run_sim(file_prefix=os.path.join(TMP, "epanet"))
    P = r.node["pressure"].iloc[0]; Q = r.link["flowrate"].iloc[0] * 3600
    V = r.link["velocity"].iloc[0]; H = r.node["head"].iloc[0]
    return P, Q, V, H


def caminho_m(Gr, n):
    return nx.shortest_path_length(Gr, "BOMBA", n, weight="L")


def caminho_trechos(Gr, n):
    pts = nx.shortest_path(Gr, "BOMBA", n)
    return [(Gr.edges[a, b]["L"], T["opcoes"][str(Gr.edges[a, b]["D"])]["d_int_mm"]) for a, b in zip(pts, pts[1:])]


# ---------------------------------------------------------------- cenários
esc, alt = lay["escolhido"], lay["alternativa"]
arr_B = esc if esc["aspersores_B"] else alt          # se o escolhido não tem B, usa a alternativa p/ "só B"
linhas, resumo = [], {}
for Dm in ("50", "75", "100"):
    Gr = montar_rede(esc, int(Dm))
    can = [n for n, d in Gr.nodes(data=True) if d["tipo"] == "canhao"]
    longe = max(can, key=lambda n: caminho_m(Gr, n))
    alto = max(can, key=lambda n: Gr.nodes[n]["z"])
    perto = min(can, key=lambda n: caminho_m(Gr, n))
    GrB = Gr if arr_B is esc else montar_rede(arr_B, int(Dm))
    bsn = [n for n, d in GrB.nodes(data=True) if d["tipo"] == "B"]
    canB = [n for n, d in GrB.nodes(data=True) if d["tipo"] == "canhao"]
    longeB = max(canB, key=lambda n: caminho_m(GrB, n))
    cen = [("só A – ponto mais distante", Gr, [longe]), ("só A – ponto mais alto", Gr, [alto]),
           ("só A – ponto mais perto", Gr, [perto])]
    # grupos de B (vizinhos na borda): o maior grupo em que TODOS ficam com pressão ≥ mínima
    grupos = []
    if bsn:
        Pmin_B = B["pressao_min_mca"]
        for n_g in range(min(len(bsn), 16), 0, -1):
            gs = [bsn[i:i + n_g] for i in range(0, len(bsn), n_g)]
            res_g = []
            for g in gs:
                P, Q, V, H = rodar(modelo_epanet(GrB, g))
                res_g.append(dict(abertos=g, Pmin=float(min(P[n] for n in g)), Q=float(Q["BOMBA"]),
                                  Hb=float(H["RECALQUE"] - H["SUCCAO"]), vmax=float(V.drop("P_SUCCAO").max())))
            if all(r_["Pmin"] >= Pmin_B for r_ in res_g):
                grupos = res_g
                break
        pior = min(grupos, key=lambda g: g["Pmin"])
        cen += [("só B – todos os B abertos juntos (teste de limite)", GrB, bsn),
                (f"só B – pior grupo ({len(pior['abertos'])} B)", GrB, pior["abertos"]),
                ("A+B – canhão mais distante + pior grupo de B", GrB, [longeB] + pior["abertos"])]
    # cada canhão sozinho (para tempos reais e gasolina)
    por_canhao = {}
    for n in can:
        P, Q, V, H = rodar(modelo_epanet(Gr, [n]))
        por_canhao[n] = dict(P=float(P[n]), Q=float(Q["BOMBA"]), Hb=float(H["RECALQUE"] - H["SUCCAO"]),
                             vmax=float(V.drop("P_SUCCAO").max()))
    for nome, Gx, abertos in cen:
        P, Q, V, H = rodar(modelo_epanet(Gx, abertos))
        Qb = float(Q["BOMBA"]); Hb = float(H["RECALQUE"] - H["SUCCAO"])
        pa = [float(P[n]) for n in abertos]
        linhas.append(dict(diametro_mm=Dm, cenario=nome, aspersores_abertos=" ".join(abertos),
                           vazao_bomba_m3h=round(Qb, 2), altura_bomba_mca=round(Hb, 1),
                           pressao_min_aspersor_mca=round(min(pa), 1), pressao_max_aspersor_mca=round(max(pa), 1),
                           velocidade_max_m_s=round(float(V.drop("P_SUCCAO").max()), 2),
                           pressao_sucção_mca=round(float(P["SUCCAO"]), 2),
                           raio_canhao_m=round(raio_na_pressao(A, float(P[abertos[0]])), 1) if abertos[0].startswith("A") else "",
                           ok_pressao="SIM" if all(p >= (A if n.startswith("A") else B)["pressao_min_mca"] for p, n in zip(pa, abertos)) else "NÃO"))
    # conta à mão do canhão mais distante
    dz = Gr.nodes[longe]["z"] + A["altura_tubo_subida_m"] - z_bomba
    Qm, Hm, Pm, perd = ponto_operacao_manual(coef_emissor(A), dz, caminho_trechos(Gr, longe))
    ep = por_canhao[longe]
    L_main = sum(d["L"] for a, b, d in Gr.edges(data=True) if d["tipo"] == "principal")
    L_B = sum(d["L"] for a, b, d in GrB.edges(data=True) if d["tipo"] == "ramal_B") if bsn else 0.0
    resumo[Dm] = dict(L_principal_m=L_main, L_ramal_B_m=L_B, longe=longe, alto=alto, perto=perto, grupos_B=grupos,
                      dist_longe_m=caminho_m(Gr, longe), por_canhao=por_canhao,
                      manual=dict(Q=Qm, H=Hm, P=Pm, perdas=perd), epanet_longe=ep,
                      vmax=max(v["vmax"] for v in por_canhao.values()),
                      Pmin=min(v["P"] for v in por_canhao.values()), Pmax=max(v["P"] for v in por_canhao.values()))
    wntr.network.write_inpfile(modelo_epanet(Gr, [longe]), str(SAIDAS / f"rede_{Dm}mm.inp"), units="CMH")
    print(f"  {Dm} mm: principal {L_main:.0f} m | canhão mais distante ({longe}, {caminho_m(Gr, longe):.0f} m): "
          f"MÃO Q={Qm:.1f} m³/h P={Pm:.1f} mca | EPANET Q={ep['Q']:.1f} P={ep['P']:.1f} "
          f"(dif. P {ep['P']-Pm:+.1f} mca) | v máx {resumo[Dm]['vmax']:.2f} m/s")

with open(SAIDAS / "cenarios_epanet.csv", "w", newline="", encoding="utf-8") as f:
    w = csv.DictWriter(f, fieldnames=list(linhas[0])); w.writeheader(); w.writerows(linhas)

# ---------------------------------------------------------------- classe de pressão e golpe
def checagens(Dm):
    r = resumo[Dm]
    Gr = montar_rede(esc, int(Dm))
    zmin = min(d["z"] for n, d in Gr.nodes(data=True))
    p_shut = BB["H0_mca"] + z_bomba - zmin - CFG["relevo"]["altura_succao_m"]      # registro fechado com bomba ligada
    v = r["vmax"]; a = T["celeridade_m_s"]; Lc = r["dist_longe_m"]
    dH_inst = a * v / G                                                       # Joukowsky (fechamento brusco)
    Tf = T["tempo_fechamento_registro_s"]
    dH_lento = 2 * Lc * v / (G * Tf) if Tf > 2 * Lc / a else dH_inst          # Michaud (fechamento lento)
    p_oper_max = max(x["P"] for x in r["por_canhao"].values()) + A["altura_tubo_subida_m"]
    pn = next((p for p in T["pn_disponiveis"] if p >= max(p_shut, p_oper_max + dH_lento)), None)
    return dict(p_registro_fechado=p_shut, golpe_brusco=dH_inst, golpe_lento=dH_lento, tempo_critico_s=2 * Lc / a,
                pn_recomendada=pn, p_oper_max=p_oper_max)


# ---------------------------------------------------------------- escolha do diâmetro e custo
existentes = T.get("existentes", {})
comp = []
for Dm in ("50", "75", "100"):
    r = resumo[Dm]; ck = checagens(Dm)
    pn = ck["pn_recomendada"] or 80
    preco = T["opcoes"][Dm][f"preco_pn{pn}"]
    m_novo = max(0.0, r["L_principal_m"] - (existentes.get(Dm, 0) if Dm == "50" else 0))
    custo = math.ceil(m_novo / 6) * preco
    # ramal B em 50 mm: usa primeiro os 140 m existentes
    sobra50 = existentes.get("50", 0) - (r["L_principal_m"] if Dm == "50" else 0)
    m_B_novo = max(0.0, r["L_ramal_B_m"] - max(sobra50, 0))
    custo += math.ceil(m_B_novo / 6) * T["opcoes"]["50"]["preco_pn60"]
    raio_long = raio_na_pressao(A, r["epanet_longe"]["P"])
    comp.append(dict(diametro_mm=Dm, comprimento_principal_m=round(r["L_principal_m"]), ramal_B_m=round(r["L_ramal_B_m"]),
                     velocidade_max_m_s=round(r["vmax"], 2), pressao_min_canhao_mca=round(r["Pmin"], 1),
                     pressao_max_canhao_mca=round(r["Pmax"], 1), raio_no_ponto_critico_m=round(raio_long, 1),
                     vazao_ponto_critico_m3h=round(r["epanet_longe"]["Q"], 1),
                     perda_ate_ponto_critico_mca=round(r["manual"]["perdas"], 1),
                     classe_PN=pn, barras_6m_novas=math.ceil(m_novo / 6), custo_tubos_R=round(custo),
                     atende_velocidade="SIM" if r["vmax"] <= T["velocidade_max_m_s"] else "NÃO",
                     atende_pressao="SIM" if r["Pmin"] >= A["pressao_min_mca"] * 0.9 else "NÃO"))
with open(SAIDAS / "comparacao_tubos.csv", "w", newline="", encoding="utf-8") as f:
    w = csv.DictWriter(f, fieldnames=list(comp[0])); w.writeheader(); w.writerows(comp)

ok = [c for c in comp if c["atende_velocidade"] == "SIM" and c["atende_pressao"] == "SIM"]
D_esc = min(ok, key=lambda c: c["custo_tubos_R"])["diametro_mm"] if ok else \
    max(comp, key=lambda c: c["pressao_min_canhao_mca"])["diametro_mm"]
wntr.network.write_inpfile(modelo_epanet(montar_rede(esc, int(D_esc)), [resumo[D_esc]["longe"]]),
                           str(SAIDAS / "rede.inp"), units="CMH")

# ---------------------------------------------------------------- bomba: potência, NPSH, horas, gasolina
r = resumo[D_esc]; ck = checagens(D_esc)
z = z_bomba
pot_motor = BB["potencia_motor_cv"] * (1 - BB["perda_altitude_por_300m"] * z / 300) * BB["fator_continuo"] * 0.7355
ops = list(r["por_canhao"].values())
Qcrit = max(o["Q"] for o in ops); Hcrit = [o["Hb"] for o in ops if o["Q"] == Qcrit][0]
pot = {k: 1000 * G * (Qcrit / 3600) * Hcrit / eta / 1000 for k, eta in BB["rendimento"].items()}   # kW no eixo
T_ag = BB["temperatura_agua_C"]
npsh_d = patm_mca(z) - pvapor_mca(T_ag) - CFG["relevo"]["altura_succao_m"] - perdas_succao(Qcrit)
# horas por rega: o layout fixou o VOLUME de cada posição; com a vazão real o tempo muda
horas, vol = 0.0, 0.0
gas = {"otimista": 0.0, "pessimista": 0.0}
for n, d in montar_rede(esc, int(D_esc)).nodes(data=True):
    if d["tipo"] != "canhao":
        continue
    v_plan = lay["canhao_projeto"]["vazao_m3h"] * d["t_h"]
    o = r["por_canhao"][n]
    t = v_plan / o["Q"]; horas += t; vol += v_plan
    kw = 1000 * G * (o["Q"] / 3600) * o["Hb"] / BB["rendimento"]["base"] / 1000
    for k in gas:
        gas[k] += kw * BB["consumo_L_kWh"][k] * t
# grupos de aspersores B
tB_plan = esc["aspersores_B"][0]["t_h"] if esc["aspersores_B"] else 0.0
for g in (r["grupos_B"] if esc["aspersores_B"] else []):
    v_plan = len(g["abertos"]) * B["vazao_m3h"] * tB_plan
    t = v_plan / g["Q"]; horas += t; vol += v_plan; g["t_h"] = t
    kw = 1000 * G * (g["Q"] / 3600) * g["Hb"] / BB["rendimento"]["base"] / 1000
    for k in gas:
        gas[k] += kw * BB["consumo_L_kWh"][k] * t
tr = lay["turno_rega_dias"]
hid = dict(diametro_escolhido=D_esc, comparacao=comp, checagens=ck, resumo={k: {kk: vv for kk, vv in v.items() if kk != "por_canhao"} for k, v in resumo.items()},
           por_canhao=r["por_canhao"], potencia_eixo_kW=pot, potencia_motor_disponivel_kW=pot_motor,
           npsh_disponivel_m=npsh_d, npsh_requerido_m=BB["npsh_requerido_m"], Q_max_m3h=Qcrit, H_no_Qmax=Hcrit,
           horas_por_rega=horas, horas_por_dia=horas / tr, volume_por_rega_m3=vol, gasolina_L_por_rega=gas,
           gasolina_L_por_dia={k: v / tr for k, v in gas.items()},
           bomba=dict(x=p_bomba.x, y=p_bomba.y, z=z_bomba), z_agua=z_agua)


# ---------------------------------------------------------------- comparação das alternativas (custo + manejo)
def avaliar_alternativa(arr, estrategia):
    """Custo de equipamentos/tubos e esforço de operação de um arranjo, com a linha principal no diâmetro escolhido."""
    PR = CFG["precos"]; L_cfg = CFG["layout"]
    Gr = montar_rede(arr, int(D_esc))
    can = [n for n, d in Gr.nodes(data=True) if d["tipo"] == "canhao"]
    bsn = [n for n, d in Gr.nodes(data=True) if d["tipo"] == "B"]
    # hidráulica de cada posição e dos grupos de B
    horas = 0.0; gas = 0.0
    for n in can:
        P, Q, V, H = rodar(modelo_epanet(Gr, [n]))
        q = float(Q["BOMBA"]); hb = float(H["RECALQUE"] - H["SUCCAO"])
        t = lay["canhao_projeto"]["vazao_m3h"] * Gr.nodes[n]["t_h"] / q
        horas += t; gas += 1000 * G * q / 3600 * hb / BB["rendimento"]["base"] / 1000 * t * 0.5
    n_grupos = 0
    if bsn:
        n_g = len(resumo[D_esc]["grupos_B"][0]["abertos"]) if resumo[D_esc]["grupos_B"] else 6
        for i in range(0, len(bsn), n_g):
            g = bsn[i:i + n_g]; n_grupos += 1
            P, Q, V, H = rodar(modelo_epanet(Gr, g))
            q = float(Q["BOMBA"]); hb = float(H["RECALQUE"] - H["SUCCAO"])
            t = len(g) * B["vazao_m3h"] * Gr.nodes[g[0]]["t_h"] / q
            horas += t; gas += 1000 * G * q / 3600 * hb / BB["rendimento"]["base"] / 1000 * t * 0.5
    L_main = sum(d["L"] for a, b, d in Gr.edges(data=True) if d["tipo"] == "principal")
    L_B = sum(d["L"] for a, b, d in Gr.edges(data=True) if d["tipo"] == "ramal_B")
    pn = ck["pn_recomendada"] or 80
    tubos = math.ceil(L_main / 6) * T["opcoes"][D_esc][f"preco_pn{pn}"] \
        + math.ceil(max(0, L_B - T.get("existentes", {}).get("50", 0)) / 6) * T["opcoes"]["50"]["preco_pn60"]
    hidrante = PR["te_75"] + PR["registro_esfera_75"] + 2 * PR["adaptador_rosca"]     # tê + registro + adaptadores
    n_canhoes = L_cfg["canhoes_em_revezamento"] if estrategia == "economica" else len(can)
    canhoes = max(0, n_canhoes - 1) * PR["canhao_A_extra"] + n_canhoes * PR["tripe_canhao"]
    bs = (math.ceil(len(bsn) / 10) * 10 * PR["aspersor_B"] + len(bsn) * (PR["haste_B"] + PR["te_50"] + PR["adaptador_rosca"])
          + n_grupos * PR["registro_esfera_50"]) if bsn else 0.0
    comum_ = PR["valvula_pe_crivo"] + PR["filtro_tela"] * (1 if bsn else 0) + PR["valvula_alivio"] + 2 * PR["manometro"] \
        + PR["registro_esfera_75"] + 10 * PR["curva_75"] + 4 * PR["luva_correr_75"]
    total = tubos + len(can) * hidrante + canhoes + bs + comum_
    trocas = len(can) + n_grupos
    mt_ = arr["metricas_sem_vento"]
    return dict(estrategia=estrategia, descricao=arr["descricao"], posicoes_canhao=len(can), aspersores_B=len(bsn),
                grupos_B=n_grupos, canhoes_a_comprar=max(0, n_canhoes - 1), CUC=round(mt_["cuc"] * 100),
                DU=round(mt_["du"] * 100), area_seca_pct=round(mt_["seca_frac"] * 100, 1),
                agua_fora_pct=round(mt_["fora_frac"] * 100), tubo_principal_m=round(L_main), ramal_B_m=round(L_B),
                horas_bomba_por_rega=round(horas, 1), horas_bomba_por_dia=round(horas / tr, 1),
                trocas_por_rega=trocas, trocas_por_dia=round(trocas / tr, 1),
                carregar_canhao_por_rega=len(can) if estrategia == "economica" else 0,
                gasolina_L_por_rega=round(gas), custo_tubos_R=round(tubos), custo_aspersores_R=round(canhoes + bs),
                custo_total_R=round(total))


estr = CFG["layout"].get("estrategia", "economica")
alts = [avaliar_alternativa(esc, estr)]
for chave in ("alternativa", "alternativa_2"):
    if chave in lay:
        d_ = lay[chave]["descricao"]
        alts.append(avaliar_alternativa(lay[chave], "misto" if d_.startswith("E2") else
                                        "canhoes_borda" if d_.startswith("E1") else "economica"))
with open(SAIDAS / "comparacao_alternativas.csv", "w", newline="", encoding="utf-8") as f:
    w = csv.DictWriter(f, fieldnames=list(alts[0])); w.writeheader(); w.writerows(alts)
hid["alternativas"] = alts
salvar_json("hidraulica.json", hid)
Gf = montar_rede(esc, int(D_esc))
salvar_json("rede.json", dict(nos={n: d for n, d in Gf.nodes(data=True)},
                              tubos=[dict(a=a, b=b, **d) for a, b, d in Gf.edges(data=True)]))

print(f"ETAPAS 6-9 – REDE  (diâmetro escolhido: {D_esc} mm)")
for c in comp:
    print(f"  {c['diametro_mm']:>3} mm: {c['comprimento_principal_m']} m, v máx {c['velocidade_max_m_s']} m/s, "
          f"P canhão {c['pressao_min_canhao_mca']}-{c['pressao_max_canhao_mca']} mca, raio crítico {c['raio_no_ponto_critico_m']} m, "
          f"PN{c['classe_PN']}, R$ {c['custo_tubos_R']} | vel {c['atende_velocidade']} pressão {c['atende_pressao']}")
print(f"  bomba: até {Qcrit:.1f} m³/h a {Hcrit:.1f} mca → eixo {pot['otimista']:.1f}-{pot['pessimista']:.1f} kW; "
      f"motor disponível ~{pot_motor:.1f} kW (7 cv, altitude {z:.0f} m, uso contínuo)")
print(f"  NPSH disponível {npsh_d:.1f} m x requerido {BB['npsh_requerido_m']} (ESTIMATIVA)")
print(f"  registro fechado: {ck['p_registro_fechado']:.0f} mca; golpe brusco +{ck['golpe_brusco']:.0f} mca, "
      f"fechando em {T['tempo_fechamento_registro_s']} s +{ck['golpe_lento']:.0f} mca → PN{ck['pn_recomendada']}")
if r["grupos_B"]:
    print(f"  aspersores B: {len(r['grupos_B'])} grupos de até {len(r['grupos_B'][0]['abertos'])} "
          f"(pressão mín. {min(g['Pmin'] for g in r['grupos_B']):.1f} mca, vazão {min(g['Q'] for g in r['grupos_B']):.1f}-"
          f"{max(g['Q'] for g in r['grupos_B']):.1f} m³/h)")
for a_ in alts:
    print(f"  [{a_['estrategia']}] {a_['posicoes_canhao']} posições + {a_['aspersores_B']} B | CUC {a_['CUC']} % | "
          f"{a_['trocas_por_dia']} trocas/dia, {a_['horas_bomba_por_dia']} h/dia | R$ {a_['custo_total_R']}")
print(f"  rega a cada {tr} dias: {horas:.1f} h de bomba ({horas/tr:.1f} h/dia), {vol:.0f} m³; gasolina "
      f"{gas['otimista']:.0f}-{gas['pessimista']:.0f} L por rega")
