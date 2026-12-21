"""Leitor mínimo de .xlsx só com a biblioteca padrão (evita instalar openpyxl).
Devolve a primeira planilha como lista de linhas (listas de strings)."""
import re, zipfile, xml.etree.ElementTree as ET
NS = {"m": "http://schemas.openxmlformats.org/spreadsheetml/2006/main"}

def _col(ref):
    n = 0
    for ch in re.match(r"[A-Z]+", ref).group():
        n = n * 26 + ord(ch) - 64
    return n - 1

def ler(caminho):
    with zipfile.ZipFile(caminho) as z:
        ss = []
        if "xl/sharedStrings.xml" in z.namelist():
            for si in ET.fromstring(z.read("xl/sharedStrings.xml")).findall("m:si", NS):
                ss.append("".join(t.text or "" for t in si.iter(f"{{{NS['m']}}}t")))
        folha = sorted(n for n in z.namelist() if n.startswith("xl/worksheets/sheet"))[0]
        linhas = []
        for row in ET.fromstring(z.read(folha)).iter(f"{{{NS['m']}}}row"):
            lin = []
            for c in row.findall("m:c", NS):
                v = c.find("m:v", NS)
                txt = "" if v is None else v.text
                if c.get("t") == "s" and txt:
                    txt = ss[int(txt)]
                elif c.get("t") == "inlineStr":
                    txt = "".join(t.text or "" for t in c.iter(f"{{{NS['m']}}}t"))
                i = _col(c.get("r"))
                lin += [""] * (i - len(lin) + 1)
                lin[i] = txt
            linhas.append(lin)
        return linhas
