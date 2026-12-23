"""ETAPA 3 – Demanda de água do milho (FAO-56).

ETo mensal por Penman-Monteith FAO-56 com as Normais INMET 1991-2020 da estação principal
(clima.estacao_pm no config.yaml).
Comparação: Hargreaves-Samani com a estação de comparação e a "evapotranspiração
potencial" publicada pelo INMET.  Correção de temperatura pela altitude da lavoura (−0,6 °C/100 m).
ETc = Kc × ETo, com Kc em 4 fases (curva FAO-56).  Chuva efetiva: método FAO/AGLW.

Saídas: saidas/demanda_mensal.csv, saidas/calendario_rega.csv, dados/demanda.json
"""
import csv
import datetime as dt
import math
import sys

from comum import CFG, DADOS, SAIDAS, fmt, salvar_json, ler_json
sys.path.insert(0, str(DADOS.parent / "scripts"))
import xlsx_simples

cl = CFG["clima"]; cu = CFG["cultura"]; so = CFG["solo"]; ir = CFG["irrigacao"]
area = ler_json("area.json")["area_utm_m2"]
z_lav = ler_json("relevo.json")["z_mediana"] + 5   # correção do DEM frente ao Google Earth
LAT = math.radians(CFG["local"]["lat"])
SOL = ler_json("sol.json") if (DADOS / "sol.json").exists() else None   # etapa 2c: nascer do sol × relevo
DIAS = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]


def normal(var, cod):
    for r in xlsx_simples.ler(DADOS / "inmet" / f"{var}.xlsx")[3:]:
        if r[0].strip() == cod:
            return [float(c) if c.strip() not in ("", "-") else None for c in r[3:15]]
    raise KeyError(var + cod)


def estacao(cod):
    for r in xlsx_simples.ler(DADOS / "inmet" / "ESTAÇÕES.xlsx")[3:]:
        if r[1].strip() == cod:
            return r[2], float(r[6])


def ra_n(m):
    """Radiação extraterrestre (MJ/m²/dia) e fotoperíodo N (h) no dia 15 do mês – FAO-56 eq. 21-34."""
    J = sum(DIAS[:m]) + 15
    dr = 1 + 0.033 * math.cos(2 * math.pi * J / 365)
    d = 0.409 * math.sin(2 * math.pi * J / 365 - 1.39)
    ws = math.acos(-math.tan(LAT) * math.tan(d))
    Ra = 24 * 60 / math.pi * 0.0820 * dr * (ws * math.sin(LAT) * math.sin(d)
                                             + math.cos(LAT) * math.cos(d) * math.sin(ws))
    return Ra, 24 / math.pi * ws


def es(T):
    return 0.6108 * math.exp(17.27 * T / (T + 237.3))


def fator_sol(rs_ra, m):
    """Radiação no terreno ÷ no plano: luz direta corrigida pela etapa 2c + difusa (Liu-Jordan/Klein) + refletida.
    Sem dados/sol.json vale 1 (terreno plano)."""
    if SOL is None:
        return 1.0
    kt = min(max(rs_ra, 0.3), 0.7)
    fd = 1.390 - 4.027 * kt + 5.531 * kt ** 2 - 3.108 * kt ** 3        # fração difusa mensal
    b = math.cos(math.radians(SOL["inclinacao_graus"]))
    return ((1 - fd) * SOL["meses"][m]["fator_direto"] + fd * SOL["ceu_visivel"] * (1 + b) / 2
            + 0.23 * (1 - b) / 2)


def eto_pm(tx, tn, ur, n_h, u10, z, m):
    """Penman-Monteith FAO-56 (eq. 6), dados mensais, G = 0."""
    T = (tx + tn) / 2
    P = 101.3 * ((293 - 0.0065 * z) / 293) ** 5.26
    gama = 0.665e-3 * P
    delta = 4098 * es(T) / (T + 237.3) ** 2
    u2 = u10 * 4.87 / math.log(67.8 * 10 - 5.42)
    esm = (es(tx) + es(tn)) / 2
    ea = ur / 100 * esm
    Ra, N = ra_n(m)
    Rs = (0.25 + 0.50 * n_h / N) * Ra
    Rso = (0.75 + 2e-5 * z) * Ra
    Rns = 0.77 * Rs * fator_sol(Rs / Ra, m)      # a nebulosidade (Rs/Rso) continua a do plano
    sig = 4.903e-9
    Rnl = sig * ((tx + 273.16) ** 4 + (tn + 273.16) ** 4) / 2 * (0.34 - 0.14 * math.sqrt(ea)) \
        * (1.35 * min(Rs / Rso, 1) - 0.35)
    Rn = Rns - Rnl
    return (0.408 * delta * Rn + gama * 900 / (T + 273) * u2 * (esm - ea)) / (delta + gama * (1 + 0.34 * u2)), u2, ea, esm


def eto_hs(tx, tn, m):
    Ra, _ = ra_n(m)
    Ra *= fator_sol(0.16 * math.sqrt(max(tx - tn, 0)), m)              # Rs/Ra de Hargreaves (FAO-56 eq. 50)
    return 0.0023 * ((tx + tn) / 2 + 17.8) * math.sqrt(max(tx - tn, 0)) * Ra * 0.408


cod = cl["estacao_pm"]; nome, z_est = estacao(cod)
cod2 = cl["estacao_comparacao"]; nome2, z_est2 = estacao(cod2)
TX, TN, UR, INSO, U = (normal(v, cod) for v in ("TMAX", "TMIN", "UR", "INSO", "VENTIN"))
PREC = normal("PREC", cod); ETP_INMET = normal("EVAPOTM", cod)
TX2, TN2, PREC2 = normal("TMAX", cod2), normal("TMIN", cod2), normal("PREC", cod2)
dT = -0.006 * (z_lav - z_est)    # ajuste de temperatura pela altitude
dT2 = -0.006 * (z_lav - z_est2)

mensal = []
for m in range(12):
    tx, tn = TX[m] + dT, TN[m] + dT
    eto, u2, ea, esm = eto_pm(tx, tn, UR[m], INSO[m] / DIAS[m], U[m], z_lav, m)
    hs = eto_hs(TX2[m] + dT2, TN2[m] + dT2, m)
    # chuva: média das duas estações (a lavoura fica entre elas)
    p = (PREC[m] + PREC2[m]) / 2
    pef = max(0.0, 0.8 * p - 25) if p > 75 else max(0.0, 0.6 * p - 10)   # FAO/AGLW mensal
    rhmin = 100 * ea / es(tx)
    mensal.append(dict(mes=m + 1, eto_pm=eto, eto_hs=hs, etp_inmet=ETP_INMET[m] / DIAS[m],
                       u2=u2, rhmin=rhmin, chuva=p, chuva_ef=pef))


def kc_mid_ajust(u2, rhmin):
    """FAO-56 eq. 62: corrige Kc_mid para vento e umidade do local."""
    h = cu["altura_planta_m"]
    return cu["kc"]["mid"] + (0.04 * (u2 - 2) - 0.004 * (rhmin - 45)) * (h / 3) ** 0.3


def kc_dia(d, kc_mid):
    f = cu["fases_dias"]; a = f["inicial"]; b = a + f["desenvolvimento"]; c = b + f["media"]; t = c + f["final"]
    k = cu["kc"]
    if d < a: return k["ini"], "inicial"
    if d < b: return k["ini"] + (kc_mid - k["ini"]) * (d - a) / (b - a), "desenvolvimento"
    if d < c: return kc_mid, "média (floração/enchimento)"
    return kc_mid + (k["end"] - kc_mid) * (d - c) / (t - c), "final (maturação)"


ciclo = sum(cu["fases_dias"].values())
AD = so["agua_disponivel_mm_cm"]; p_fator = cu["fator_p"]; zr = cu["raiz_efetiva_m"]

calendario = []
resumo_plantios = {}
for plantio in cu["plantios_simulados"]:
    mm, dd = map(int, plantio.split("-"))
    d0 = dt.date(2027, mm, dd)
    picos = []
    fases = {}
    for d in range(ciclo):
        data = d0 + dt.timedelta(days=d)
        M = mensal[data.month - 1]
        kmid = kc_mid_ajust(M["u2"], M["rhmin"])
        kc, fase = kc_dia(d, kmid)
        etc = kc * M["eto_pm"]          # base: Penman-Monteith (método padrão FAO-56)
        etc_hs = kc * M["eto_hs"]       # pessimista: Hargreaves (superestima em clima úmido)
        pef_d = M["chuva_ef"] / DIAS[data.month - 1]
        liq = max(0.0, etc - pef_d)
        liq_hs = max(0.0, etc_hs - pef_d)
        frac = min(1.0, d / (cu["fases_dias"]["inicial"] + cu["fases_dias"]["desenvolvimento"]))
        z_raiz = zr["inicial"] + (zr["maxima"] - zr["inicial"]) * frac
        fases.setdefault(fase, []).append((data, kc, etc, liq, z_raiz, etc_hs, liq_hs))
        picos.append((etc, etc_hs))
    linhas = []
    for fase, v in fases.items():
        z_m = sum(x[4] for x in v) / len(v)
        for cen in ("pessimista", "otimista"):
            i_etc, i_liq = (5, 6) if cen == "pessimista" else (2, 3)
            etc_m = sum(x[i_etc] for x in v) / len(v); liq_m = sum(x[i_liq] for x in v) / len(v)
            ef = ir["eficiencia"][cen]
            ad = AD["pessimista" if cen == "pessimista" else "otimista"]
            lrn = ad * z_m * 100 * p_fator       # lâmina real necessária máx. (mm)
            # turno de rega: quantos dias a reserva do solo aguenta com ETc da fase
            tr = max(1, math.floor(lrn / max(etc_m, 0.1)))
            lam_liq = tr * etc_m
            lam_bruta = lam_liq / ef
            linhas.append(dict(plantio=plantio, fase=fase, inicio=v[0][0].isoformat(),
                               fim=v[-1][0].isoformat(), dias=len(v), kc_medio=round(sum(x[1] for x in v) / len(v), 2),
                               etc_mm_dia=round(etc_m, 2), chuva_ef_mm_dia=round(etc_m - liq_m, 2),
                               cenario=cen, eficiencia=ef, turno_rega_dias=tr,
                               lamina_liquida_mm=round(lam_liq, 1), lamina_bruta_mm=round(lam_bruta, 1),
                               m3_por_rega=round(lam_bruta / 1000 * area, 1),
                               m3_dia_sem_chuva=round(etc_m / ef / 1000 * area, 1),
                               m3_dia_descontando_chuva=round(liq_m / ef / 1000 * area, 1),
                               total_fase_m3=round(liq_m * len(v) / ef / 1000 * area, 0)))
    calendario += linhas
    resumo_plantios[plantio] = dict(etc_pico=max(x[0] for x in picos), etc_pico_hs=max(x[1] for x in picos),
                                    total_m3_pess=sum(l["total_fase_m3"] for l in linhas if l["cenario"] == "pessimista"),
                                    total_m3_otim=sum(l["total_fase_m3"] for l in linhas if l["cenario"] == "otimista"))

with open(SAIDAS / "demanda_mensal.csv", "w", newline="", encoding="utf-8") as f:
    w = csv.DictWriter(f, fieldnames=list(mensal[0])); w.writeheader()
    for r in mensal: w.writerow({k: round(v, 2) for k, v in r.items()})
with open(SAIDAS / "calendario_rega.csv", "w", newline="", encoding="utf-8") as f:
    w = csv.DictWriter(f, fieldnames=list(calendario[0])); w.writeheader(); w.writerows(calendario)

# critério de projeto: o pior pico (fase média sem chuva) entre os plantios simulados
# critério de projeto: o pico (fase média sem chuva) do plantio informado; se não houver, o pior plantio
pp = cu.get("plantio_projeto")
if pp in resumo_plantios:
    etc_proj = resumo_plantios[pp]["etc_pico"]; etc_proj_hs = resumo_plantios[pp]["etc_pico_hs"]
else:
    etc_proj = max(r["etc_pico"] for r in resumo_plantios.values())          # base (PM)
    etc_proj_hs = max(r["etc_pico_hs"] for r in resumo_plantios.values())    # pessimista (HS)
etc_pior = max(r["etc_pico"] for r in resumo_plantios.values())
ef_p = ir["eficiencia"]["pessimista"]; ef_o = ir["eficiencia"]["otimista"]
lrn_proj = {c: AD[c] * zr["maxima"] * 100 * p_fator for c in ("pessimista", "base", "otimista")}
tr_proj = {c: max(1, math.floor(v / etc_proj)) for c, v in lrn_proj.items()}
fs = [fator_sol(0.5, m) for m in range(12)]
res = dict(fator_sol_mensal=[round(v, 4) for v in fs], plantio_projeto=pp, etc_pior_plantio_mm_dia=etc_pior, estacao_pm=f"{nome} ({cod})", estacao_comp=f"{nome2} ({cod2})", z_lavoura=z_lav,
           etc_projeto_mm_dia=etc_proj, etc_projeto_hs_mm_dia=etc_proj_hs,
           bruta_mm_dia={"otimista": etc_proj / ef_o, "base": etc_proj / ef_p, "pessimista": etc_proj_hs / ef_p},
           m3_dia={"otimista": etc_proj / ef_o / 1000 * area, "base": etc_proj / ef_p / 1000 * area,
                   "pessimista": etc_proj_hs / ef_p / 1000 * area},
           lrn_mm=lrn_proj, turno_rega_dias=tr_proj,
           mensal=mensal, plantios=resumo_plantios)
salvar_json("demanda.json", res)

print("ETAPA 3 – DEMANDA (FAO-56, INMET 1991-2020)")
print(f"  ETo PM ({nome}) mm/dia: " + " ".join(f"{r['eto_pm']:.1f}" for r in mensal))
print(f"  ETo HS ({nome2}) mm/dia: " + " ".join(f"{r['eto_hs']:.1f}" for r in mensal))
print(f"  chuva média (mm/mês)    : " + " ".join(f"{r['chuva']:.0f}" for r in mensal))
for p, r in resumo_plantios.items():
    print(f"  plantio {p}: ETc pico {r['etc_pico']:.1f} (HS {r['etc_pico_hs']:.1f}) mm/d; irrigação no ciclo {r['total_m3_otim']:.0f}-{r['total_m3_pess']:.0f} m³")
print(f"  PROJETO: ETc {etc_proj:.1f} (pess. {etc_proj_hs:.1f}) mm/d → bruta " +
      ", ".join(f"{k} {v:.1f}" for k, v in res['bruta_mm_dia'].items()) + " mm/d → " +
      ", ".join(f"{k} {v:.0f}" for k, v in res['m3_dia'].items()) + f" m³/dia; LRN {lrn_proj}; TR {tr_proj}")
