"""Original Lunavo vector pictograms; no third-party icon outlines.
Run with fontTools to reproduce the bundled font/map."""
from math import cos, sin, pi, hypot
from pathlib import Path
import json
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen

HERE = Path(__file__).resolve().parent
UPM = 1000
# A 24-unit house grid: round caps, consistent 1.8-unit stroke, open silhouettes.
class Glyph:
    def __init__(self): self.pen = TTGlyphPen(None)
    def poly(self, points):
        pts = [(round(1000/24*x), round(830-1000/24*y)) for x,y in points]
        if len(pts)<3: return
        self.pen.moveTo(pts[0])
        for p in pts[1:]: self.pen.lineTo(p)
        self.pen.closePath()
    def disk(self, x, y, r):
        self.poly([(x+r*cos(2*pi*i/24), y+r*sin(2*pi*i/24)) for i in range(24)])
    def line(self, points, width=1.8, closed=False):
        seq=list(points) + ([points[0]] if closed else [])
        r=width/2
        for (x,y),(u,v) in zip(seq,seq[1:]):
            d=hypot(u-x,v-y)
            if not d: continue
            a,b=(v-y)*r/d,-(u-x)*r/d
            self.poly([(x+a,y+b),(u+a,v+b),(u-a,v-b),(x-a,y-b)])
        for x,y in points: self.disk(x,y,r)
    def circle(self,x,y,r,width=1.8): self.line([(x+r*cos(2*pi*i/32),y+r*sin(2*pi*i/32)) for i in range(32)],width,True)
    def rect(self,x,y,w,h,r=0):
        if not r: self.poly([(x,y),(x+w,y),(x+w,y+h),(x,y+h)]); return
        points=[]
        for cx,cy,a in [(x+w-r,y+r,-pi/2),(x+w-r,y+h-r,0),(x+r,y+h-r,pi/2),(x+r,y+r,pi)]:
            points.extend((cx+r*cos(a+pi*i/16),cy+r*sin(a+pi*i/16)) for i in range(9))
        self.poly(points)
    def arrow(self, x,y,d):
        self.line([(x-4*d,y-4),(x,y),(x-4*d,y+4)])
    def heart(self, filled=False):
        p=[(12,21),(3.8,13.2),(2.6,9.3),(3.9,5.8),(7.5,4.4),(10.2,5.5),(12,7.7),(13.8,5.5),(16.5,4.4),(20.1,5.8),(21.4,9.3),(20.2,13.2)]
        (self.poly(p) if filled else self.line(p,1.8,True))

shapes={}
def add(name, fn):
    g=Glyph();fn(g);shapes[name]=g.pen.glyph()
def seq(*fn): return lambda g:[f(g) for f in fn]
L=lambda pts,w=1.8:lambda g:g.line(pts,w)
D=lambda x,y,r:lambda g:g.disk(x,y,r)
C=lambda x,y,r,w=1.8:lambda g:g.circle(x,y,r,w)
R=lambda x,y,w,h,r=0:lambda g:g.rect(x,y,w,h,r)
P=lambda pts:lambda g:g.poly(pts)
add('menu_open',seq(L([(4,5),(20,5)]),L([(4,12),(15,12)]),L([(4,19),(20,19)])))
add('search',seq(C(10,10,6),L([(14.4,14.4),(20.5,20.5)])))
add('graphic_eq',seq(L([(3,12),(6,12),(8,5),(12,19),(15,8),(18,12),(21,12)])))
add('favorite',lambda g:g.heart());add('favorite_fill',lambda g:g.heart(True))
add('add',seq(L([(5,12),(19,12)]),L([(12,5),(12,19)])))
add('close',seq(L([(6,6),(18,18)]),L([(18,6),(6,18)])))
add('settings',seq(C(12,12,6.6),C(12,12,2.4),lambda g:[g.line([(12+7*cos(a),12+7*sin(a)),(12+10*cos(a),12+10*sin(a))],2.2) for a in [i*pi/4 for i in range(8)]]))
add('arrow_back',seq(L([(20,12),(4,12)]),L([(10,6),(4,12),(10,18)])))
add('queue_music',seq(L([(3,5),(15,5)]),L([(3,10),(15,10)]),L([(3,15),(10,15)]),L([(18,8),(18,18)]),D(15.7,18.3,2.4),L([(18,8),(22,7)])))
add('lyrics',seq(L([(5,3),(14,3),(19,8),(19,21),(5,21),(5,3)]),L([(14,3),(14,8),(19,8)]),L([(8,11),(16,11)]),L([(8,14),(16,14)]),L([(8,17),(13,17)])))
add('explicit',seq(L([(5,4),(19,4),(19,20),(5,20),(5,4)]),L([(15.5,8),(9,8),(9,16),(15.5,16)]),L([(9,12),(14,12)])))
add('more_horiz',seq(D(5,12,1.7),D(12,12,1.7),D(19,12,1.7)))
add('error',seq(C(12,12,9),L([(12,6),(12,13)]),D(12,17,1.1)))
add('account_circle',seq(C(12,12,9),C(12,9,3),L([(6,18),(7.5,15),(10,14),(14,14),(16.5,15),(18,18)])))
add('travel_explore',seq(C(10.5,10.5,6.5),L([(15,15),(21,21)]),L([(10.5,5),(10.5,16)]),L([(5,10.5),(16,10.5)])))
add('search_off',seq(C(10,10,6),L([(14.4,14.4),(20.5,20.5)]),L([(4,20),(20,4)],2.3)))
add('shuffle',seq(L([(3,6),(7,6),(17,18),(21,18)]),L([(3,18),(7,18),(11,13)]),L([(14,9),(17,6),(21,6)]),lambda g:g.arrow(21,6,1),lambda g:g.arrow(21,18,1)))
for name,one in [('repeat',False),('repeat_one',True)]:
    add(name,seq(L([(4,9),(4,6),(20,6)]),lambda g:g.arrow(20,6,1),L([(20,15),(20,18),(4,18)]),lambda g:g.arrow(4,18,-1),*( [L([(10,10),(12,9),(12,15)],1.5)] if one else [] )))
for name,vol in [('volume_off',0),('volume_down',1),('volume_up',2)]:
    speaker=P([(3,9),(7,9),(12,5),(12,19),(7,15),(3,15)])
    waves=[]
    if vol==0: waves=[L([(16,9),(21,15)]),L([(21,9),(16,15)])]
    else:
        waves=[L([(15+3*cos(a),12+3*sin(a)) for a in [(-pi/3)+i*pi/12 for i in range(9)]])]
        if vol==2: waves.append(L([(14+6*cos(a),12+6*sin(a)) for a in [(-pi/3)+i*pi/12 for i in range(9)]]))
    add(name,seq(speaker,*waves))
add('collapse_content',seq(L([(4,4),(10,10)]),L([(5,10),(10,10),(10,5)]),L([(20,20),(14,14)]),L([(19,14),(14,14),(14,19)])))
add('expand_content',seq(L([(9,4),(4,4),(4,9)]),L([(15,20),(20,20),(20,15)]),L([(4,4),(9,9)]),L([(20,20),(15,15)])))
add('album',seq(C(12,12,9),C(12,12,2.2),L([(15,6),(18,9)])))
add('push_pin',seq(L([(8,4),(16,4),(15,10),(19,14),(5,14),(9,10),(8,4)]),L([(12,14),(12,21)])))
add('thumb_down',seq(L([(4,4),(4,13),(8,13),(8,4),(4,4)]),L([(8,5),(18,5),(20,8),(19,13),(15,13),(14,20),(11,20),(10,17),(8,13)])))
add('keyboard_arrow_down',L([(5,9),(12,16),(19,9)]))
add('skip_previous',seq(P([(17,5),(7,12),(17,19)]),R(3,5,2.5,14,1)))
add('skip_next',seq(P([(7,5),(17,12),(7,19)]),R(18.5,5,2.5,14,1)))
add('pause',seq(R(6,5,4,14,1),R(14,5,4,14,1)))
add('play_arrow',P([(7,4),(20,12),(7,20)]))
order=['.notdef']+list(shapes)
font=FontBuilder(UPM,isTTF=True);font.setupGlyphOrder(order)
cp={name:0xE000+i for i,name in enumerate(shapes)}
font.setupCharacterMap({v:k for k,v in cp.items()})
font.setupGlyf({'.notdef':TTGlyphPen(None).glyph(),**shapes})
font.setupHorizontalMetrics({name:(UPM,0) for name in order})
font.setupHorizontalHeader(ascent=830,descent=-170)
font.setupNameTable({'familyName':'Lunavo Symbols','styleName':'Regular','uniqueFontIdentifier':'LunavoSymbols-Regular-1','fullName':'Lunavo Symbols Regular','psName':'LunavoSymbols-Regular','version':'Version 1.0'})
font.setupOS2(sTypoAscender=830,sTypoDescender=-170,usWinAscent=830,usWinDescent=170);font.setupPost();font.setupMaxp()
font.font["head"].created=2082844800;font.font["head"].modified=2082844800
font.font.recalcTimestamp=False;font.save(HERE/'LunavoSymbols.ttf')
(HERE/'icons.json').write_text(json.dumps(cp,indent=2)+'\n')
