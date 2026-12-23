"""RELATÓRIO – gera saidas/relatorio.md (até ~3 páginas) com os números dos passos anteriores."""
import csv
import math

from comum import CFG, SAIDAS, fmt, ler_json

A, B, BB, T = CFG["aspersor_A"], CFG["aspersor_B"], CFG["bomba"], CFG["tubos"]
ar, rel, dm = ler_json("area.json"), ler_json("relevo.json"), ler_json("demanda.json")
lay, hid = ler_json("layout.json"), ler_json("hidraulica.json")
esc, alt = lay["escolhido"], lay["alternativa"]
D = hid["diametro_escolhido"]; rs = hid["resumo"][D]; ck = hid["checagens"]
comp = {c["diametro_mm"]: c for c in hid["comparacao"]}
gr = rs.get("grupos_B") or []
mt, mv = esc["metricas_sem_vento"], esc["metricas_com_vento"]
pot = hid["potencia_eixo_kW"]; pm = hid["potencia_motor_disponivel_kW"]
tot_mat = [r for r in csv.reader(open(SAIDAS / "materiais.csv", encoding="utf-8"))][-1][5]
f0, f1 = fmt, lambda x: fmt(x, 1)

# veredito da bomba
# hidráulica ok pela curva ESTIMADA; o que decide é o motor
if pot["pessimista"] <= pm:
    veredito = "SERVE"
elif pot["otimista"] <= pm:
    veredito = "NO LIMITE – não compre sem a curva do fabricante"
else:
    veredito = "NÃO SERVE"
# bomba recomendada se esta não servir (ponto de trabalho com 10 % de folga)
Qreq = hid["Q_max_m3h"] * 1.05
Hreq = hid["H_no_Qmax"] * 1.10        # ponto de trabalho do canhão (o pior caso de potência) + 10 %
kw_req = 9.81 * Qreq / 3600 * Hreq / 0.5
cv_req = kw_req / (1 - BB["perda_altitude_por_300m"] * hid["bomba"]["z"] / 300) / BB["fator_continuo"] / 0.7355

cal = list(csv.DictReader(open(SAIDAS / "calendario_rega.csv", encoding="utf-8")))


def linha_plantio(p):
    ls = [c for c in cal if c["plantio"] == p and c["cenario"] == "pessimista"]
    return " · ".join(f"{c['fase'].split(' ')[0]} ({c['inicio'][5:].replace('-', '/')}): rega a cada "
                      f"**{min(int(c['turno_rega_dias']), 7)} d**, {float(c['m3_dia_descontando_chuva']):.0f} m³/dia" for c in ls)


txt = f"""# Projeto de irrigação por aspersão – milho (lat {CFG["local"]["lat"]}, lon {CFG["local"]["lon"]})

*Gerado pelos scripts em `scripts/` a partir de `config.yaml`. Valores marcados **ESTIMATIVA** não têm ficha
de fabricante ou medição; **HIPÓTESE** = dado não informado. Data: 21/12/2026.*

## 1. Veredito da bomba Buffalo 2½×2" 7 cv – **{veredito}**

- O projeto pede até **{f1(hid['Q_max_m3h'])} m³/h a {f1(hid['H_no_Qmax'])} mca** (um canhão ligado) e
  **{f1(max(g['Q'] for g in gr)) if gr else '-'} m³/h a {f1(max(g['Hb'] for g in gr)) if gr else '-'} mca** (um grupo de aspersores B).
  Pela curva ESTIMADA (H = 56·(1−(Q/36)²)) a bomba chega lá.
- **O motor é o ponto fraco:** o eixo pede {f1(pot['otimista'])}–{f1(pot['pessimista'])} kW (rendimento ESTIMADO 55–40 %).
  O motor de 7 cv, a {f0(hid['bomba']['z'],0)} m de altitude e em uso contínuo, entrega ≈ **{f1(pm)} kW**. Se a bomba real
  tiver rendimento baixo, o motor “afoga”, a rotação cai e a vazão e a pressão caem junto.
- **Antes de comprar:** peça à Buffalo/loja a **curva vazão × altura** e o rendimento. Os números “56 mca / 36 m³/h”
  aparecem iguais no anúncio de outra marca (B4T 716) – podem ter sido copiados.
- **Se não servir**, especifique: **≥ {f1(Qreq)} m³/h a ≥ {f0(Hreq,0)} mca**, motor **≥ {math.ceil(cv_req)} cv** (gasolina ou diesel),
  sucção 2½" ou 3", recalque 2" ou maior.
- Canhões de 40–45 m de raio **não funcionam com esta bomba**: o Plona KL2500 (catálogo oficial) precisa de 42–49 m³/h
  a 50 mca só no bocal. Com esta bomba, o raio máximo prático é ≈ 30 m.

## 2. O projeto escolhido

**{esc['descricao']}** (decisão: um canhão fixo por posição, mínimo de manejo).

| | escolhido | alternativa ({alt['descricao'][:2]}) |
|---|---|---|
| canhões fixos (Phelps 20 m³/h) | **{len(esc['canhoes'])}** (1 já existe) | {len(alt['canhoes'])} |
| aspersores B (Agropolo NY-30, bocal 4,0×4,6) | **{len(esc['aspersores_B'])}** em {len(gr)} grupos de até {len(gr[0]['abertos']) if gr else 0} | {len(alt['aspersores_B'])} |
| uniformidade CUC / DU (sem vento) | **{mt['cuc']*100:.0f} % / {mt['du']*100:.0f} %** | {alt['metricas_sem_vento']['cuc']*100:.0f} % / {alt['metricas_sem_vento']['du']*100:.0f} % |
| com vento NE (ESTIMATIVA) | {mv['cuc']*100:.0f} % / {mv['du']*100:.0f} % | {alt['metricas_com_vento']['cuc']*100:.0f} % / {alt['metricas_com_vento']['du']*100:.0f} % |
| área seca (< 50 % da média) | {mt['seca_frac']*100:.1f} % | {alt['metricas_sem_vento']['seca_frac']*100:.1f} % |
| água que cai fora da lavoura | {mt['fora_frac']*100:.0f} % | {alt['metricas_sem_vento']['fora_frac']*100:.0f} % |

- Lavoura: **{f0(ar['area_utm_m2'],0)} m²** (UTM 23S; Google Earth {f0(ar['area_google_earth_m2'],0)} m², diferença {f1(ar['dif_utm_vs_ge_pct'])} %).
- Bomba na margem do córrego, no ponto mais perto da lavoura (≈ {f0(ar['dist_corrego_area_m'],0)} m), 1,5 m acima da água.
- Linha principal **PVC {D} mm PN{ck['pn_recomendada']}**, {f0(rs['L_principal_m'],0)} m; ramais dos B em PVC 50 mm,
  {f0(rs['L_ramal_B_m'],0)} m (usa os 140 m que vocês já têm).
- **Nunca ligue canhão e grupo de B juntos:** no EPANET a pressão cai para ≈ 10 mca.
- Materiais e custo: `materiais.csv` – total ESTIMADO **R$ {f0(float(tot_mat),0)}** (preços Mercado Livre 21/12/2026,
  sem frete, cola, mão de obra e bomba). Mapa: `mapa.html`, `lamina.png`, `projeto.kml`.

### Tubos: 50 × 75 × 100 mm (EPANET, canhão mais distante a {f0(rs['dist_longe_m'],0)} m)

| PVC | velocidade máx. | pressão nos canhões | raio no pior ponto | classe | custo tubos |
|---|---|---|---|---|---|
""" + "\n".join(f"| {c['diametro_mm']} mm | {f1(c['velocidade_max_m_s'])} m/s | {f1(c['pressao_min_canhao_mca'])}–{f1(c['pressao_max_canhao_mca'])} mca "
                f"| {f1(c['raio_no_ponto_critico_m'])} m | PN{c['classe_PN']} | R$ {f0(c['custo_tubos_R'],0)} "
                f"{'✔' if c['atende_velocidade']=='SIM' and c['atende_pressao']=='SIM' else '✘'} |" for c in hid["comparacao"]) + f"""

- **50 mm não serve** para a linha principal (água a {f1(comp['50']['velocidade_max_m_s'])} m/s e canhão a {f1(comp['50']['pressao_min_canhao_mca'])} mca).
  **75 mm** é o mais barato que atende; 100 mm só ganha ≈ 1 m de raio.
- **Conferência à mão (Hazen-Williams):** canhão mais distante, linha {D} mm → Q = {f1(rs['manual']['Q'])} m³/h,
  P = {f1(rs['manual']['P'])} mca; EPANET: Q = {f1(rs['epanet_longe']['Q'])} m³/h, P = {f1(rs['epanet_longe']['P'])} mca.
  Diferença de {f1(abs(rs['epanet_longe']['P']-rs['manual']['P']))} mca.
- **NPSH:** disponível {f1(hid['npsh_disponivel_m'])} m × requerido 2,5–4 m (ESTIMATIVA) → **ok**, desde que a sucção
  fique ≤ 1,5 m, curta, sem vazamento de ar e com crivo limpo.
- **Golpe de aríete:** fechar um registro de uma vez soma ≈ {f0(ck['golpe_brusco'],0)} mca; fechando em ≥ 10 s, ≈ {f0(ck['golpe_lento'],0)} mca.
  Com a bomba ligada e tudo fechado a rede vê ≈ {f0(ck['p_registro_fechado'],0)} mca → **PVC PN60 no mínimo** (PN40 não serve),
  válvula de alívio na saída da bomba e **abrir o próximo registro antes de fechar o anterior**.

## 3. Calendário de rega e operação

- Demanda de pico (FAO-56, normais INMET 1991-2020 de {dm["estacao_pm"]}; Hargreaves de {dm["estacao_comp"]} como pessimista):
  ETc **{f1(dm['etc_projeto_mm_dia'])} mm/dia** (pessimista {f1(dm['etc_projeto_hs_mm_dia'])}) → **{f0(dm['m3_dia']['otimista'],0)}–{f0(dm['m3_dia']['pessimista'],0)} m³/dia**
  com eficiência 75–65 %.
- Projeto: rega a cada **{lay['turno_rega_dias']} dias**, lâmina líquida {f0(lay['lamina_liquida_mm'],0)} mm, bruta {f0(lay['lamina_bruta_mm'],0)} mm.
  Solo argiloso: reserva útil ≈ {f0(dm['lrn_mm']['base'],0)} mm na raiz de 50 cm.
- **Por rega:** {f1(hid['horas_por_rega'])} h de bomba ({f1(hid['horas_por_dia'])} h/dia no pico), {f0(hid['volume_por_rega_m3'],0)} m³,
  **{f0(hid['gasolina_L_por_rega']['otimista'],0)}–{f0(hid['gasolina_L_por_rega']['pessimista'],0)} L de gasolina**
  ({f0(hid['gasolina_L_por_dia']['otimista'],0)}–{f0(hid['gasolina_L_por_dia']['pessimista'],0)} L/dia; consumo ESTIMADO 0,4–0,6 L/kWh).
  O tanque de um motor 7 cv dura ≈ 1,5–2 h → use um galão externo.
- **Rotina:** canhões um por vez (≈ {f1(esc['canhoes'][0]['t_h'])} h cada) e grupos de B um por vez (≈ {f1(gr[0]['t_h']) if gr else '-'} h cada).
  Para trocar de posição, abra o próximo registro e só então feche o anterior, devagar.
- **Quando regar** (plantio é HIPÓTESE – pessimista):
  - Plantio 15/out (safra): a chuva cobre quase tudo; regar só em veranico de 5+ dias sem chuva.
  - Plantio 15/mar: {linha_plantio('03-15')}. O **brejo** tem água até junho e pode ser a 2ª captação.
  - Plantio 01/jul (seca): {linha_plantio('07-01')}. É o caso mais exigente e define o projeto.
  - Na fase inicial, regue lâminas menores (≈ 15–20 mm) com mais frequência.

## 4. Hipóteses principais
- Pressão de trabalho do Phelps 619 = 35 mca e raio ∝ P^0,3 (tendência do catálogo Plona KS1500). Fabricante não publica tabela.
- Perfil de lâmina triangular; vento NE de 1,5 m/s desloca o padrão 8 % do raio (INMET dá direção e velocidade média só).
- Relevo do Copernicus DEM 30 m (≈ 16 pixels na lavoura; cotas ≈ 6 m abaixo do Google Earth; erro de metros).
- Água disponível 1,0–1,5 mm/cm; infiltração de 8–30 mm/h. Intensidade dos canhões ≈ {f1(esc['canhoes'][0]['intens_mm_h'])} mm/h
  (círculo cheio) e dos B ≈ {f1(lay['intensidade_B_mm_h'])} mm/h → sem enxurrada se o solo infiltrar ≥ 8 mm/h.
- Rendimento da bomba 40–55 %, NPSH requerido 2,5–4 m, consumo do motor 0,4–0,6 L/kWh, diâmetros internos dos tubos.
- Horas disponíveis 6–10 h/dia e mês de plantio não informados.

## 5. O que medir no local antes de comprar
1. **Vazão do córrego na seca** (garrafa em 5 m de trecho reto × 0,08 m² de seção). O projeto puxa ≈ 5,3 L/s.
2. **Desnível real** bomba → ponto mais alto, com mangueira de nível ou GPS de precisão (o DEM erra metros).
3. **Teste da bomba:** registro e manômetro na saída. Anote a pressão com tudo fechado (deve dar ≈ 56 mca) e com um canhão aberto.
4. **Infiltração do solo** (anel ou cilindro) e textura numa análise de solo.
5. **Rosca e bocal do Phelps** e, se possível, a tabela de pressão × vazão × raio com o vendedor.
6. Onde ficam estrada, casa e mata, para conferir o desenho dos setores.

## 6. Água e licença
- **IGAM:** captação em curso d'água precisa de **outorga** ou de **cadastro de uso insignificante**.
  Em grande parte de MG o limite de uso insignificante para captação superficial é ≈ 1 L/s; esta captação usa ≈ 5 L/s
  e provavelmente exige outorga. Confirme com o IGAM/SEMAD (Sistema Estadual de Informações sobre Recursos Hídricos).
- **APP:** a lavoura fica a ≈ {f0(ar['dist_corrego_area_m'],0)} m do córrego. Rio com menos de 10 m de largura tem APP de 30 m
  (Código Florestal), salvo área rural consolidada no CAR. O brejo também pode ser área protegida. Verifique no CAR antes de
  instalar a bomba e os tubos na margem.
"""
(SAIDAS / "relatorio.md").write_text(txt, encoding="utf-8")
print(f"RELATÓRIO: saidas/relatorio.md ({len(txt.split())} palavras) – veredito da bomba: {veredito}")
