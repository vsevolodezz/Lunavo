#!/usr/bin/env python3
"""Check real adb PNG pixels from the synthetic full hero; no third-party deps."""
import sys,struct,zlib,pathlib
p=pathlib.Path(sys.argv[1]); data=p.read_bytes();assert data.startswith(b'\x89PNG\r\n\x1a\n')
off=8;chunks=[]
while off<len(data):
 n=struct.unpack_from('>I',data,off)[0];typ=data[off+4:off+8];payload=data[off+8:off+8+n];off+=n+12
 if typ==b'IHDR':w,h,depth,ct,comp,filt,interlace=struct.unpack('>IIBBBBB',payload)
 elif typ==b'IDAT':chunks.append(payload)
 elif typ==b'IEND':break
assert (depth,ct,comp,filt,interlace) in [(8,2,0,0,0),(8,6,0,0,0)], 'Unsupported screenshot PNG'
bpp=3 if ct==2 else 4;stride=w*bpp;raw=zlib.decompress(b''.join(chunks));assert len(raw)==h*(stride+1);above=bytearray(stride);max_span=0;rows=0
for y in range(h):
 pp=y*(stride+1);f=raw[pp];row=bytearray(raw[pp+1:pp+1+stride]);assert f<=4
 for i in range(stride):
  a=row[i-bpp] if i>=bpp else 0;b=above[i];c=above[i-bpp] if i>=bpp else 0
  pred=0 if f==0 else a if f==1 else b if f==2 else (a+b)//2 if f==3 else min((a,b,c),key=lambda x:abs((a+b-c)-x))
  row[i]=(row[i]+pred)&255
 above=row
 current=0;best=0
 for x in range(w):
  r,g,b=row[x*bpp:x*bpp+3]
  hit=r>=235 and g<=35 and 90<=b<=130
  current=current+1 if hit else 0;best=max(best,current)
 max_span=max(max_span,best)
 if best>=380:rows+=1
print(f'Screenshot {w}x{h}; longest synthetic magenta row={max_span}px; rows >=380px={rows}')
assert 380<=max_span<=420 and rows>=120,'Actual card artwork did not fill ~408px expected hero width'
