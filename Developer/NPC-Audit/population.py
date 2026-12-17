from lookup import *
from collections import Counter,defaultdict
def jo(s):
 h=0
 for x in s.lower().encode():
  h=((h+x)*1025)&0xffffffff;h^=h>>6
 h=h*9&0xffffffff;h^=h>>11
 return h*32769&0xffffffff
def population():
 f=open('../game/data.rpf','rb')
 a=rows('data-index');i=next(i for i,x in enumerate(a) if x['offset']=='0x1aaf0000')
 b=b''.join(fetch(f,int(x['offset'],16)) for x in a[i:i+40])
 assert b[:4]==b'PSIN' and b[0x271c50:0x271c54]==b'LSCH' and u(b,28)==0x262000
 for i in range(512):
  bucket=0x1a0+i*0x1310
  for j in range(16):
   pos=bucket+16+j*304
   key=struct.unpack_from('<Q',b,pos+8)[0]
   if not key:continue
   arrays={}
   for field in (0x18,0x40,0x50,0x70,0xa8,0xb8):
    q=pos+field
    if 0<u(b,q)<512 and u(b,q)==u(b,q+4) and u(b,q+8)&0xfffff==4:
     start=struct.unpack_from('<Q',b,q+8)[0]>>20
     assert start+u(b,q)*4<=0xf120
     arrays[field]=[u(b,0x2621d0+start+4*k) for k in range(u(b,q))]
   yield pos,key,arrays
catalog={int(k,16):v for k,v in json.load(open(glob.glob('*/source/target/*catalog*')[0],encoding='utf8'))['peds'].items()}
def vocab():
 s=Path(glob.glob('*/source/target/*catalog*')[0]).read_text(encoding='utf8')
 tokens=set(re.findall('[a-z][a-z0-9]{2,}',s.lower()))
 tokens.update('swimwear female male local general young middleage middleaged old adult casual beachwear swim sporty lowerclass upperclass middleclass affluent wealthy wealth rich oldage lowincome middleincome highincome average poor normal upper lower middle standard tourist resort everyday tourists party tourists locals bikini bikinis swimwear beachgoer beachgoers athletic build light medium heavy skinny overweight fat obese large thin winter summer native male female pedmodel outfits outfit clothing clothes dress shirt shoes shorts sandals bikini beach shirtless topless nude naked nudity swimshorts swimsuits swimsuit sexy nightclub nightlife bar beachparty partywear urban rural clubwear trendy swimtrunks summerwear casualwear jackets bras boots hoodies tops underwear underpants briefs pants shorts'.split())
 tokens.update(f'outfit_{i:02}' for i in range(200))
 for x in catalog.values():
  parts=x['model'].split('_')
  tokens.update('_'.join(parts[i:j]) for i in range(len(parts)) for j in range(i+1,len(parts)+1))
 return {jo(t):t for t in sorted(tokens) if t}
if __name__=='__main__':
 a=list(population());v=vocab()
 print(len(a),len(set(k for p,k,d in a)),Counter(catalog.get(k,{}).get('category') for p,k,d in a))
 for f in sorted(set(f for p,k,d in a for f in d)):
  c=Counter(t for p,k,d in a for t in d.get(f,[]))
  print(hex(f),len(c),sum(c.values()),[(v.get(t,hex(t)),n) for t,n in c.most_common(10)])
 print('swim',Counter(hex(f) for p,k,d in a for f in d if jo('swimwear') in d[f]))
 print('samples',[(hex(p),catalog.get(k,{}).get('model'),[v.get(t,hex(t)) for t in d[80]]) for p,k,d in a if jo('swimwear') in d.get(80,[])][:6])
