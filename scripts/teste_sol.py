"""Testes da etapa 2c (sol): .venv/bin/python scripts/teste_sol.py"""
import importlib
import math

import numpy as np

s = importlib.import_module("02c_sol")
LAT = math.radians(-20)
JUN, DEZ = math.radians(23.44), math.radians(-23.44)
plano = np.zeros((1, 72))
z = np.zeros(1)


def perto(a, b, tol, o_que):
    assert abs(a - b) <= tol, f"{o_que}: {a} em vez de {b}"


# nascer: cos(azimute) = sen(declinação)/cos(latitude); em junho nasce a nordeste, em dezembro a sudeste
h0, a0, h1, a1 = s.nascer_por(LAT, JUN)
perto(a0, math.degrees(math.acos(math.sin(JUN) / math.cos(LAT))), 1e-6, "azimute do nascer")
perto(a0 + a1, 360, 1e-6, "nascer e pôr simétricos")
assert a0 < 90 < s.nascer_por(LAT, DEZ)[1]
assert h1 - h0 < 12 < s.nascer_por(LAT, DEZ)[2] - s.nascer_por(LAT, DEZ)[0]
perto(s.nascer_por(LAT, 0.0)[1], 90, 1e-6, "equinócio nasce no leste")
# ao meio-dia a altura é 90° − |lat − declinação|, com o sol ao norte em junho
alt, az = s.sol(LAT, JUN, 12)
perto(math.degrees(alt), 90 - 43.44, 1e-6, "altura ao meio-dia"); perto(math.cos(az), 1, 1e-9, "sol ao norte")
# terreno plano e aberto não muda nada
rb, h = s.fator_direto(LAT, JUN, z, z, plano)
perto(rb, 1, 1e-9, "plano"); perto(h, h1 - h0, 0.2, "horas de sol")
# no inverno do sul, encosta virada para o norte recebe mais e para o sul, menos
norte, sul = (s.fator_direto(LAT, JUN, z, z + g, plano)[0] for g in (-0.2, 0.2))
assert norte > 1.1 > 0.9 > sul, (norte, sul)
# leste e oeste iguais são simétricos no dia inteiro
le, oe = (s.fator_direto(LAT, JUN, z + g, z, plano)[0] for g in (-0.2, 0.2)); perto(le, oe, 1e-9, "leste/oeste")
# morro de 20° a leste atrasa o sol da manhã
morro = plano.copy(); morro[0, 0:36] = math.radians(20)
rb2, h2 = s.fator_direto(LAT, JUN, z, z, morro)
assert rb2 < 1 and 1 < h - h2 < 3, (rb2, h - h2)
print("sol: ok")
