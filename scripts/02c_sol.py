"""ETAPA 2c – Sol: onde nasce e se põe, sombra dos morros e incidência na inclinação da lavoura.

Para o dia 15 de cada mês:
  * posição do sol a cada 10 min (declinação e ângulo horário, FAO-56 eq. 24-25);
  * horizonte de cada ponto da lavoura, tirado do relevo: sol abaixo dele = sombra;
  * Rb = radiação DIRETA que chega ao terreno inclinado ÷ a que chegaria num terreno plano sem morros,
    com o sol baixo pesando menos (transmitância 0,75 elevada à massa de ar) [ESTIMATIVA].
A etapa 3 junta Rb com a luz difusa e corrige a evapotranspiração. Terreno plano e aberto dá fator 1.

Limites: relevo de 30 m, só até `relevo.margem_m` da lavoura (morro mais longe não entra) e de SUPERFÍCIE
(mata alta conta como morro).

Saída: dados/sol.json
"""
import math

import numpy as np

DIAS = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
TAU = 0.75          # transmitância do céu limpo [ESTIMATIVA]
PASSO_H = 1 / 6     # 10 min


def declinacao(mes):
    J = sum(DIAS[:mes]) + 15
    return 0.409 * math.sin(2 * math.pi * J / 365 - 1.39)


def sol(lat, dec, hora):
    """(altura, azimute) em radianos; hora solar; azimute a partir do norte, sentido horário."""
    w = math.pi / 12 * (hora - 12)
    leste = -math.cos(dec) * math.sin(w)
    norte = math.sin(dec) * math.cos(lat) - math.cos(dec) * math.sin(lat) * math.cos(w)
    cima = math.sin(dec) * math.sin(lat) + math.cos(dec) * math.cos(lat) * math.cos(w)
    return math.asin(max(-1.0, min(1.0, cima))), math.atan2(leste, norte) % (2 * math.pi)


def nascer_por(lat, dec):
    """(hora do nascer, azimute do nascer, hora do pôr, azimute do pôr) no horizonte plano; azimutes em graus."""
    ws = math.acos(max(-1.0, min(1.0, -math.tan(lat) * math.tan(dec)))) * 12 / math.pi
    return (12 - ws, math.degrees(sol(lat, dec, 12 - ws)[1]), 12 + ws, math.degrees(sol(lat, dec, 12 + ws)[1]))


def fator_direto(lat, dec, dzdx, dzdy, horizonte):
    """Rb médio e horas de sol direto. dzdx/dzdy: inclinação (leste/norte) por ponto; horizonte[ponto, azimute] rad."""
    n = 1 / np.sqrt(1 + dzdx ** 2 + dzdy ** 2)
    inclinado = plano = 0.0
    horas = 0.0
    k = horizonte.shape[1]
    for h in np.arange(PASSO_H / 2, 24, PASSO_H):
        alt, az = sol(lat, dec, h)
        if alt <= 0:
            continue
        peso = TAU ** (1 / max(math.sin(alt), 0.02))
        v = horizonte[:, int(round(az / (2 * math.pi) * k)) % k] < alt
        # cosseno entre o sol e a normal do terreno
        c = n * (math.sin(alt) - math.cos(alt) * (math.sin(az) * dzdx + math.cos(az) * dzdy))
        inclinado += peso * float((np.maximum(c, 0) * v).mean())
        plano += peso * math.sin(alt)
        horas += float(v.mean()) * PASSO_H
    return inclinado / plano, horas


def principal():
    import geopandas as gpd
    import rasterio
    import shapely

    from comum import CFG, DADOS, salvar_json

    lat = math.radians(CFG["local"]["lat"])
    area = gpd.read_file(DADOS / "geometria.gpkg", layer="area").geometry[0]
    with rasterio.open(DADOS / "dem_utm.tif") as r:
        z = r.read(1).astype(float); t = r.transform
    z[z <= 0] = np.nan                                   # cantos sem dado depois da reprojeção
    res = t.a

    def cota(x, y):
        c = np.floor((np.asarray(x) - t.c) / res).astype(int); l = np.floor((t.f - np.asarray(y)) / res).astype(int)
        ok = (c >= 0) & (c < z.shape[1]) & (l >= 0) & (l < z.shape[0])
        out = np.full(np.shape(x), np.nan); out[ok] = z[l[ok], c[ok]]
        return out

    x0, y0, x1, y1 = area.bounds
    X, Y = np.meshgrid(np.arange(x0, x1, 10.0) + 5, np.arange(y0, y1, 10.0) + 5)
    dentro = shapely.contains_xy(area, X, Y); X, Y = X[dentro], Y[dentro]
    # inclinação em 60 m, coerente com a resolução real do relevo (30 m)
    dzdx = (cota(X + 30, Y) - cota(X - 30, Y)) / 60; dzdy = (cota(X, Y + 30) - cota(X, Y - 30)) / 60
    ok = np.isfinite(dzdx) & np.isfinite(dzdy); X, Y, dzdx, dzdy = X[ok], Y[ok], dzdx[ok], dzdy[ok]
    if not len(X):
        raise SystemExit("02c_sol: o relevo não cobre a lavoura; rode antes scripts/02_relevo.py.")
    az = np.radians(np.arange(0, 360, 5))
    dist = np.arange(30.0, CFG["relevo"]["margem_m"] + 1, 10.0)
    zp = cota(X, Y)
    hor = np.zeros((len(X), len(az)))
    for k, a in enumerate(az):
        zz = cota(X[:, None] + dist * math.sin(a), Y[:, None] + dist * math.cos(a))
        hor[:, k] = np.maximum(0, np.nan_to_num(np.arctan2(zz - zp[:, None], dist), nan=0.0).max(axis=1))

    gx, gy = float(dzdx.mean()), float(dzdy.mean())
    meses = []
    for m in range(12):
        d = declinacao(m); h0, a0, h1, a1 = nascer_por(lat, d)
        rb, horas = fator_direto(lat, d, dzdx, dzdy, hor)
        meses.append(dict(mes=m + 1, nascer_h=h0, nascer_azimute=a0, por_h=h1, por_azimute=a1,
                          horas_sol_plano=h1 - h0, horas_sol_local=horas, fator_direto=rb))
    salvar_json("sol.json", dict(
        inclinacao_graus=math.degrees(math.atan(math.hypot(gx, gy))),
        face_azimute=math.degrees(math.atan2(-gx, -gy)) % 360,            # para onde o terreno desce
        ceu_visivel=float((np.cos(hor) ** 2).mean()), meses=meses,
        nota="hora solar; azimute a partir do norte, sentido horário"))
    f = [x["fator_direto"] for x in meses]
    print("ETAPA 2c – SOL")
    print(f"  inclinação média {math.degrees(math.atan(math.hypot(gx, gy))):.1f}°, "
          f"descendo para {math.degrees(math.atan2(-gx, -gy)) % 360:.0f}° (0 = norte, 90 = leste)")
    for i in (5, 11):
        q = meses[i]
        print(f"  mês {q['mes']:2d}: nasce a {q['nascer_azimute']:.0f}°, põe-se a {q['por_azimute']:.0f}°; sol direto "
              f"{q['horas_sol_local']:.1f} de {q['horas_sol_plano']:.1f} h; fator da luz direta {q['fator_direto']:.3f}")
    print(f"  fator da luz direta no ano: {min(f):.3f} a {max(f):.3f} (1 = terreno plano e aberto)")


if __name__ == "__main__":
    principal()
