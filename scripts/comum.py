"""Funções comuns: leitura da configuração, caminhos, geometria e hidráulica básica.
Todos os scripts importam daqui para não repetir conta."""
import json
import math
import os
import re
from pathlib import Path

import yaml

RAIZ = Path(__file__).resolve().parent.parent
# config.yaml tem os dados do sítio e NÃO vai para o git; sem ele vale o exemplo fictício.
ARQ_CONFIG = Path(os.environ.get("IRRIGA_CONFIG") or
                  next(p for p in (RAIZ / "config.yaml", RAIZ / "config.exemplo.yaml") if p.exists()))
CFG = yaml.safe_load(open(ARQ_CONFIG, encoding="utf-8"))
DADOS = Path(os.environ.get("IRRIGA_DADOS") or RAIZ / CFG["arquivos"]["pasta_dados"])
SAIDAS = Path(os.environ.get("IRRIGA_SAIDAS") or RAIZ / CFG["arquivos"]["pasta_saidas"])
DADOS.mkdir(parents=True, exist_ok=True)
SAIDAS.mkdir(parents=True, exist_ok=True)
EPSG = CFG["local"]["epsg_utm"]
G = 9.81


# ------------------------------------------------------------------ arquivos
def salvar_json(nome, obj):
    """Guarda resultados intermediários em dados/ (um script passa ao outro)."""
    with open(DADOS / nome, "w", encoding="utf-8") as f:
        json.dump(obj, f, ensure_ascii=False, indent=1, default=float)


def ler_json(nome):
    with open(DADOS / nome, encoding="utf-8") as f:
        return json.load(f)


def ler_kml(caminho):
    """Lê o KML do Google Earth sem bibliotecas extras.
    Devolve lista de (nome, tipo, [(lon, lat), ...])."""
    txt = open(caminho, encoding="utf-8").read()
    feicoes = []
    for pm in re.findall(r"<Placemark.*?</Placemark>", txt, re.S):
        nome = re.search(r"<name>(.*?)</name>", pm, re.S).group(1).strip()
        tipo = "Polygon" if "<Polygon" in pm else "LineString" if "<LineString" in pm else "Point"
        coords = re.search(r"<coordinates>(.*?)</coordinates>", pm, re.S).group(1).split()
        pts = [tuple(map(float, c.split(",")[:2])) for c in coords]
        feicoes.append((nome, tipo, pts))
    return feicoes


# ------------------------------------------------------------------ hidráulica
def hazen_williams_J(Q_m3h, d_mm, C=None):
    """Perda de carga unitária (m/m) – fórmula de Hazen-Williams (SI):
    J = 10,67 · Q^1,852 / (C^1,852 · D^4,87), Q em m³/s, D em m."""
    C = C or CFG["tubos"]["C_hazen"]
    Q = Q_m3h / 3600.0
    D = d_mm / 1000.0
    return 10.67 * Q ** 1.852 / (C ** 1.852 * D ** 4.87)


def velocidade(Q_m3h, d_mm):
    return (Q_m3h / 3600.0) / (math.pi * (d_mm / 1000.0) ** 2 / 4)


def curva_bomba(Q_m3h):
    """[ESTIMATIVA] H = H0 · (1 − (Q/Qmax)²). Sem curva do fabricante."""
    b = CFG["bomba"]
    return b["H0_mca"] * (1 - (Q_m3h / b["Qmax_m3h"]) ** 2)


def coef_emissor(asp):
    """Aspersor como orifício: Q = K·√P  →  K = Qnom/√Pnom  (m³/h por mca^0,5)."""
    return asp["vazao_m3h"] / math.sqrt(asp["pressao_nominal_mca"])


def patm_mca(z):
    """Pressão atmosférica (mca) pela altitude – atmosfera padrão."""
    p_kpa = 101.325 * (1 - 2.25577e-5 * z) ** 5.25588
    return p_kpa / 9.79


def pvapor_mca(T):
    """Pressão de vapor da água (mca) – Tetens."""
    return 0.6108 * math.exp(17.27 * T / (T + 237.3)) / 9.79


def fmt(x, n=1):
    """Número no formato brasileiro (vírgula decimal)."""
    s = f"{x:,.{n}f}"
    return s.replace(",", "X").replace(".", ",").replace("X", ".")


def perdas_succao(Q_m3h):
    """Perda na sucção: tubo (Hazen-Williams) + válvula de pé com crivo + curvas (K·v²/2g)."""
    s = CFG["succao"]
    v = velocidade(Q_m3h, s["diametro_mm"])
    return hazen_williams_J(Q_m3h, s["diametro_mm"]) * s["comprimento_m"] \
        + (s["K_valvula_pe_crivo"] + s["K_curvas"]) * v ** 2 / (2 * G)


def ponto_operacao_manual(K, desnivel_m, trechos, Q_extra=0.0):
    """CONTA À MÃO (Hazen-Williams) do ponto de operação com UM emissor no fim da linha.
    Resolve por bissecção:  H_bomba(Q) = altura de sucção + desnível + perdas + P_aspersor,
    com P_aspersor = (Q/K)².   trechos = [(comprimento_m, d_int_mm), ...]
    Devolve (Q m³/h, H bomba mca, P no aspersor mca, perdas mca)."""
    hs = CFG["relevo"]["altura_succao_m"]
    lo, hi = 0.01, CFG["bomba"]["Qmax_m3h"] - 0.01
    for _ in range(80):
        Q = (lo + hi) / 2
        perdas = perdas_succao(Q) + sum(hazen_williams_J(Q, d) * Lm for Lm, d in trechos) * 1.10  # +10 % localizadas
        sobra = curva_bomba(Q) - hs - desnivel_m - perdas - (Q / K) ** 2
        if sobra > 0:
            lo = Q
        else:
            hi = Q
    return Q, curva_bomba(Q), (Q / K) ** 2, perdas


def raio_na_pressao(asp, P):
    """Raio molhado na pressão P [ESTIMATIVA: R ∝ P^0,3]."""
    return asp["raio_m"] * (max(P, 1e-3) / asp["pressao_nominal_mca"]) ** asp.get("expoente_raio_pressao", 0.3)
