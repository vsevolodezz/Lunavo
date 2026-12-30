const fs=require('node:fs'),vm=require('node:vm'),assert=require('node:assert/strict'),path=require('node:path');
vm.runInThisContext(fs.readFileSync(path.join(__dirname,'theme.js'),'utf8'));
assert.equal(LunavoMaterial.seed(Array(64).fill(0xffcc00)),0xffcc00);
assert.equal(LunavoMaterial.seed(Array(64).fill(0x424242)),0x9c4dff);
const samples=Array.from({length:4096},(_,i)=>(i*718811+1357)&0xffffff);
assert.equal(LunavoMaterial.seed(samples),LunavoMaterial.seed(samples));
const expected=[0xffedc3,0x3d2f00,0xffcc00,0x6f5700,0xdfc47a,0x3d2f00,0x574504,0xcdb36a,0xdcfc63,0x2a3400,0xc0df49,0x4f6100,0x171309,0xebe1d0,0x171309,0x171309,0x3e392c,0x110e05,0x1f1b10,0x241f14,0x2e2a1e,0x393428,0xebe1d0,0x4e4632,0xd2c5ab,0x9a9078,0x4e4632,0xebe1d0,0x353024,0x745b00,0xf1c100,0x000000,0x000000,0xffb4ab,0x690005,0x93000a,0xffdad6,0xffe08b,0xf1c100,0x241a00,0x584400,0xfde093,0xdfc47a,0x241a00,0x574504,0xd0f058,0xb5d33e,0x171e00,0x3e4c00,0xfecb00,0x8b7533,0xc0df49,0x7d7667,0x80765f];
assert.deepEqual(LunavoMaterial.palette(0xffcc00,0,true),expected);
assert.deepEqual(LunavoMaterial.palette(0x9c4dff,0,true),[0xd8b9ff,0x450086,0xae71ff,0x170033,0xd8b9ff,0x401b6e,0x5a3689,0xcda8ff,0xffaedb,0x610048,0xf151bc,0x240018,0x16111b,0xe9dfee,0x16111b,0x16111b,0x3d3742,0x110c16,0x1e1a24,0x221e28,0x2d2833,0x38333e,0xe9dfee,0x4c4355,0xcec2d7,0x978da1,0x4c4355,0xe9dfee,0x342e39,0x7e26e0,0xd8b9ff,0x000000,0x000000,0xffb4ab,0x690005,0x93000a,0xffdad6,0xeddcff,0xd8b9ff,0x290055,0x6300bb,0xeddcff,0xd8b9ff,0x290055,0x573486,0xffd8ea,0xffaedb,0x3c002b,0x880066,0x9849fb,0x8a66bb,0xd538a4,0x7b7481,0x7d7386]);
let variants=new Set();for(let i=0;i<7;i++)for(let d of [false,true]){
  const p=LunavoMaterial.palette(0x9c4dff,i,d);assert.equal(p.length,54);assert.ok(p.every(x=>Number.isInteger(x)&&x>=0&&x<=0xffffff));variants.add(p.join(','));
  assert.notEqual(p[0],p[1]);assert.notEqual(p[14],p[22]);
  if(i===6)assert.equal(p[0]>>16,(p[0]>>8)&255);
}assert.equal(variants.size,14);console.log('PASS Material 2021 cover seeds, 7 variants and both themes');

// Regression: the selected row must use its matching container ink, and the singing
// highlight must use the current scheme's colors rather than light fixed RGB values.
const linear=x=>{const v=x/255;return v<=.04045?v/12.92:((v+.055)/1.055)**2.4;};
const luminance=c=>.2126*linear(c>>16&255)+.7152*linear(c>>8&255)+.0722*linear(c&255);
const contrast=(a,b)=>{a=luminance(a);b=luminance(b);return (Math.max(a,b)+.05)/(Math.min(a,b)+.05);};
for(const seed of [0x9c4dff,0xe8175d,0xffcc00,0x444444,0x00bfa5,0x00a3ff,0x001133,0xff0000,0x00ff00,0x0000ff])for(let i=0;i<7;i++)for(const dark of [false,true]){
  const p=LunavoMaterial.palette(seed,i,dark);
  assert.ok(contrast(p[7],p[6])>=4.5,'secondary container ink');
  for(let j=0;j<=10;j++){
    const t=.1+.9*j/10;let ink=0;
    for(let shift=16;shift>=0;shift-=8){const a=p[22]>>shift&255,b=p[0]>>shift&255;ink|=Math.round(a+(b-a)*t)<<shift;}
    assert.ok(contrast(ink,p[14])>=4.5,'lyric ink against scheme surface');
  }
}
console.log('PASS selected row and lyric contrast in 140 schemes');
