// Lunavo compatibility: Kotlin Random(seed) uses XorWow rather than Java LCG.
class SeededRandom {
  private x: number; private y: number; private z=0; private w=0; private v: number; private addend: number;
  constructor(seed: number) {
    this.x=seed|0; this.y=seed>>31; this.v=~seed;
    this.addend=(seed<<10)^(this.y>>>4);
    for(let i=0;i<64;i++)this.nextWord();
  }
  private nextWord(): number {
    const t=this.x^(this.x>>>2);
    this.x=this.y; this.y=this.z; this.z=this.w; this.w=this.v;
    this.v=t^(t<<1)^this.v^(this.v<<4);
    this.addend=(this.addend+362437)|0;
    return (this.v+this.addend)|0;
  }
  private nextBits(n:number):number {const word=this.nextWord();return n===0?0:word>>>(32-n);}
  nextInt(n:number):number {
    if(n<=0)return 0;
    if((n&-n)===n)return this.nextBits(31-Math.clz32(n));
    let bits:number, val:number;
    do {bits=this.nextWord()>>>1;val=bits%n;}while(((bits-val+n-1)|0)<0);
    return val;
  }
  nextDouble():number{return (this.nextBits(26)*0x8000000+this.nextBits(27))/0x20000000000000;}
}
