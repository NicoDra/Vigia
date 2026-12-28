"""Regenera el kit y el manual de Vigía en Windows con Python, Chrome y Pillow."""
from pathlib import Path
from tempfile import TemporaryDirectory
import subprocess
import re
from PIL import Image

base = Path(__file__).resolve().parent
logos = base / "logos"
icons = base / "icons"
for folder in (logos, icons):
    folder.mkdir(exist_ok=True)
chrome = Path("C:/Program Files/Google/Chrome/Application/chrome.exe")
source = (base.parent / "concepts/vigia-v2.svg").read_text(encoding="utf8")
owl = source.split("</title>")[1].split("</svg>")[0].replace(' fill="black"', "")
small = owl.replace('r="17"', 'r="16"').replace('cy="128"', 'cy="136"').replace('cx="88"', 'cx="80"').replace('cx="168"', 'cx="176"')
letters = '''<path d="M0 20H35L68 120 101 20H135L85 157H51Z"/>
<circle cx="158" cy="31" r="17"/><path d="M142 55H174V157H142Z"/>
<path fill-rule="evenodd" d="M266 55H297V148Q297 207 237 207Q211 207 194 196L204 171Q220 181 237 181Q266 181 266 153V146Q254 160 234 160C174 160 174 52 235 52Q255 52 266 67ZM265 106C265 70 220 70 220 106S265 142 265 106Z"/>
<path d="M315 55H347V157H315ZM316 42 338 8H372L339 42Z"/>
<path fill-rule="evenodd" d="M370 62Q390 52 414 52Q460 52 460 96V157H430V145Q418 160 397 160C351 160 349 95 406 95H429Q429 68 377 85ZM429 114H412C383 114 390 147 418 134Q429 129 429 114Z"/>'''

def svg(body, width=256, height=256, color="#102B31"):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
            f'viewBox="0 0 {width} {height}" fill="{color}" role="img" aria-label="Vigía">'
            f'<title>Vigía</title>{body}</svg>')

forms = {
    "simbolo": (owl,256,256),
    "bandeja": (small,256,256),
    "nombre": (letters,466,216),
    "horizontal": (owl+f'<g transform="translate(280 32)">{letters}</g>',746,256),
    "vertical": (f'<g transform="translate(105 0)">{owl}</g><g transform="translate(49 263) scale(.8)">{letters}</g>',466,438),
}
palette = {"noche":"#102B31","menta":"#73E6BC","blanco":"#FFFFFF","negro":"#000000"}
for form, shapes in forms.items():
    for tone, color in palette.items():
        (logos/f"{form}-{tone}.svg").write_text(svg(*shapes,color), encoding="utf8")

tile = svg('<rect width="256" height="256" rx="56" fill="#102B31"/>'
           f'<g transform="translate(28 28) scale(.78125)">{owl}</g>', color=palette["menta"])
(logos/"aplicacion.svg").write_text(tile,encoding="utf8")

def mark(form="horizontal", tone="noche", width=300):
    return f'<div style="width:{width}px">{svg(*forms[form],palette[tone])}</div>'

def rgb(h):
    return ", ".join(str(x) for x in bytes.fromhex(h[1:]))

def luminance(h):
    def linear(v):
        v/=255
        return v/12.92 if v<=.04045 else ((v+.055)/1.055)**2.4
    return sum(w*linear(x) for w,x in zip((.2126,.7152,.0722),bytes.fromhex(h[1:])))

def contrast(a,b):
    lo,hi=sorted([luminance(a),luminance(b)])
    return f"{(hi+.05)/(lo+.05):.1f}:1".replace(".",",")

night,mint,paper,pine="#102B31","#73E6BC","#F5F6EE","#00684F"
pages=[]
def page(title, subtitle, body, dark=False):
    n=len(pages)+1
    pages.append(f'''<section class="{"dark" if dark else ""}">
    <header>{mark("horizontal","menta" if dark else "noche",104)}<span>VIGÍA　 /　 IDENTIDAD VISUAL</span><span>0{n}　 /　 06</span></header>
    <h1>{title}</h1><p>{subtitle}</p>{body}</section>''')

pages.append(f'''<section class="dark">
<header><span>MANUAL DE MARCA</span><span>EDICIÓN 01　 /　 WINDOWS</span></header>
<div class="center" style="height:487px">{mark("horizontal","menta",660)}</div>
<footer><b>Tu consumo de IA, siempre a la vista.</b><span>IDENTIDAD VISUAL　 /　 01</span></footer></section>''')

page("Una mirada atenta.","El búho identifica a Vigía incluso cuando solo quedan 16 píxeles.",
f'''<div class="row"><div class="center panel">{mark("simbolo","noche",310)}</div>
<article><h2>El símbolo</h2>Dos ojos abiertos y un rostro compacto. La mirada se mantiene igual en todos los estados de consumo.
<h2>El nombre</h2>Escribí <b>Vigía</b>, con mayúscula inicial y tilde en la segunda i. En archivos y comandos se admite <b>vigia</b>.
<h2>La firma</h2>Usá el dibujo vectorial del nombre. La V y el acento acompañan los ángulos de las orejas. No lo recompongas con una fuente.</article></div>''')

page("Una firma para cada espacio.","Priorizá la composición horizontal. En la bandeja, usá solamente el búho.",
f'''<div class="row">
<div class="panel stack"><div class="safe">{mark(width=307)}</div><b>Horizontal · desde 96 px</b></div>
<div class="panel stack dark">{mark("vertical","menta",202)}<b>Vertical · desde 80 px</b></div>
<div class="panel stack" style="background:{mint}">{mark("simbolo","noche",152)}<b>Símbolo · desde 16 px</b></div></div>
<p class="note">Dejá libre un diámetro de pupila alrededor de la firma (34 unidades por cada 256 del símbolo). En iconos de sistema usá el archivo preparado: ya incluye su margen.</p>''')

colors=[("Noche",night,"Fondo oscuro y texto"),("Menta",mint,"Marca sobre Noche"),("Papel",paper,"Fondo claro"),("Pino",pine,"Acciones sobre Papel")]
swatches="".join(f'<div class="panel swatch" style="background:{h};color:{paper if h in (night,pine) else night}"><b>{name}</b><code>{h}<br>RGB {rgb(h)}</code>{use}</div>' for name,h,use in colors)
page("Color y contraste.","La menta distingue a Vigía. El color de una alerta se reserva para información que requiere atención.",
f'''<div class="row">{swatches}</div>
<div class="note">Contraste de texto: Noche sobre Papel, <b>{contrast(night,paper)}</b>　 /　 Menta sobre Noche, <b>{contrast(mint,night)}</b>　 /　 Pino sobre Papel, <b>{contrast(pine,paper)}</b>.<br>
Evitá Menta sobre Papel. Sobre fondos ajenos, elegí la versión blanca o negra con mayor contraste.</div>''')

page("Tipografía y voz.","Usá Segoe UI, disponible en Windows. Reservá el dibujo del nombre para la firma.",
'''<div class="row"><div class="panel specimen">
<span>SEMIBOLD　 /　 22 PX</span><div style="font-size:22px;font-weight:600">Cuota restante</div>
<span>REGULAR　 /　 15 PX</span><div style="font-size:15px">Se renueva en 2 h 15 min</div>
<span>SEMIBOLD　 /　 18 PX</span><div style="font-size:18px;font-weight:600">72 % restante</div>
<span>REGULAR　 /　 13 PX</span><div style="font-size:13px">Actualizado hace 3 min</div></div>
<article><h2>Primero el dato</h2>Mostrá cuánto queda y cuándo se renueva. Si el dato no está disponible, no lo reemplaces por cero.
<h2>Hablá de vos</h2>Usá frases breves: «Conectá tu cuenta» o «Volvé a intentar». Identificá al proveedor cuando haya varias cuentas.
<h2>Errores con salida</h2>«No pudimos actualizar Kimi. Revisá tu clave». Acompañá el color con texto.</article></div>''')

page("Junto al reloj.","Usá el búho monocromo en la bandeja y el icono con fondo para el ejecutable.",
f'''<div class="row"><div class="panel stack" style="background:{paper};color:{night}">
<div style="width:126px">{tile}</div><b>Aplicación · vigia.ico</b></div>
<div style="flex:1.6"><div class="ladder">{"".join(f'<div>{mark("bandeja" if n<32 else "simbolo","blanco",n)}<span>{n} px</span></div>' for n in [48,32,24,20,16])}</div>
<div class="tray">Bandeja oscura {mark("bandeja","blanco",16)} <b>16:53</b></div>
<div class="tray" style="background:white;color:{night}">Bandeja clara {mark("bandeja","negro",16)} <b>16:53</b></div></div></div>
<div class="note">De 16 a 24 px usá la versión de bandeja, con pupilas ajustadas. Desde 32 px usá el símbolo principal.<br>No estires el búho, no agregues sombras ni contornos y no tapes los ojos con porcentajes o alertas.</div>''',True)

css="""@page{size:1200px 720px;margin:0}*{box-sizing:border-box;print-color-adjust:exact}
body{margin:0;font:21px/1.42 'Segoe UI',sans-serif;color:#102b31}svg{display:block;width:100%;height:auto}
section{width:1200px;height:720px;break-after:page;padding:46px 64px;background:#f5f6ee}section:last-child{break-after:auto}
.dark{background:#102b31;color:#f5f6ee}header,footer,.row,.tray,.ladder{display:flex;align-items:center;justify-content:space-between;gap:20px}
header,footer{height:64px;border-bottom:1px solid #819792}footer{border:0;border-top:1px solid #819792}
span,code{font:15px/1.6 Consolas,monospace;letter-spacing:.7px}h1{font-size:53px;letter-spacing:-2px;line-height:1.1;margin:35px 0 12px}
p{margin:0 0 30px}.center,.stack{display:flex;align-items:center;justify-content:center}.row{align-items:stretch}
.panel{background:white;border-radius:18px;flex:1;min-height:324px}.panel.dark{background:#102b31}
.stack,.swatch,.specimen{display:flex;flex-direction:column;justify-content:space-between;padding:32px 20px}
.stack>div{margin:auto}.stack b{font-size:18px}.safe{outline:1px dashed #819792;padding:14px}
article{flex:1.2;font-size:19px;padding:0 0 0 25px}h2{margin:20px 0 5px;font-size:24px}h2:first-child{margin-top:0}
.note{margin-top:26px;font-size:18px;line-height:1.6}.swatch{font-size:17px;min-height:290px}.swatch b{font-size:28px}
.specimen{padding:28px 38px}.specimen span{color:#00684f;font-size:13px}.specimen div{margin-bottom:12px}
.ladder{height:158px;padding:0 30px;align-items:baseline}.ladder span{display:block;margin-top:18px}.tray{background:#232427;padding:21px 25px;font-size:16px}.tray div{margin-left:auto}"""
manual='<!doctype html><html lang="es"><meta charset="UTF-8"><title>Vigía · Manual de marca</title><style>'+css+'</style>'+''.join(pages)+'</html>'
with TemporaryDirectory() as tmp:
    folder=Path(tmp)
    def render(name, html, *args):
        path=folder/name
        path.write_text(html,encoding="utf8")
        subprocess.run([chrome,"--headless","--disable-gpu","--no-first-run",f"--user-data-dir={folder/'profile'}",*args,path.as_uri()],check=True,timeout=40)
    render("manual.html", manual, "--no-pdf-header-footer", f"--print-to-pdf={base/'Manual-Vigia.pdf'}")
    sprites=[]
    jobs=[]
    y=0
    for kind in ["app","blanco","negro"]:
        for size in [16,20,24,32,40,48,64,128,256]:
            art=tile if kind=="app" else svg(small if size<=24 else owl,color=palette[kind])
            sprites.append(f'<div style="width:{size}px;height:{size}px">{art}</div>')
            jobs.append((kind,size,y))
            y+=size
    render("icons.html","<style>body{margin:0}svg{display:block;width:100%;height:100%}</style>"+"".join(sprites),
           "--default-background-color=00000000",f"--window-size=512,{y+128}",f"--screenshot={folder/'icons.png'}")
    sheet=Image.open(folder/"icons.png")
    for kind,size,top in jobs:
        sheet.crop((0,top,size,top+size)).save(icons/f"{kind}-{size}.png")
    main=Image.open(icons/"app-256.png")
    main.save(icons/"vigia.ico",sizes=[(n,n) for n in (16,20,24,32,40,48,64,128,256)],
              append_images=[Image.open(icons/f"app-{n}.png") for n in (16,20,24,32,40,48,64,128)])
