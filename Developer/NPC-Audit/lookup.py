import csv,sys,zlib,re,struct,collections,glob,json
from pathlib import Path
out=Path(__file__).parent
def rows(name):return list(csv.DictReader((out/(name+'.csv')).open(encoding='utf-8-sig')))
def fetch(f,p):
 f.seek(p);z=zlib.decompressobj();v=z.decompress(f.read(65536))
 while not z.eof:
  x=f.read(65536)
  if not x:raise ValueError(p)
  v+=z.decompress(x)
 return v
def arc(name):
 f=open('../game/'+name+'.rpf','rb')
 for x in rows(Path(name).name+'-index'):
  p=int(x['offset'],16)
  if x['type']=='30445250' or name=='data' or name=='common':yield p,fetch(f,p)
def u(b,p):return struct.unpack_from('<I',b,p)[0]
def blocks(b):
 if b[16:20]!=b'0DRP':return []
 start=u(b,56)-0x50000000
 count=u(b,76)&65535
 if not(0<start<len(b) and count<4096 and start+count*16<=len(b)):return []
 return [(u(b,j),u(b,j+8)-0x50000000,u(b,j+4)) for j in range(start,start+count*16,16)]
if __name__=='__main__':
 import numpy as np
 vals={}
 for x in rows('street-looks'):
  for k in ['base_id','second_word']:vals[int(x[k],16)]=k
 for x in rows('street-2026-12-14'):
  if x['event']=='wardrobe':vals[int(x['details'][9:17],16)]='wardrobe'
 for k,v in json.load(open(glob.glob('*/source/target/*catalog*')[0],encoding='utf8'))['peds'].items():vals[int(k,16)&0xffffffff]='model_lo'
 for x in rows('pieces'):vals[int(x['item'],16)]='piece'
 vals.pop(0,None)
 lut=np.zeros(1<<24,dtype=bool)
 for v in vals:lut[v&0xffffff]=True
 for name in sys.argv[1:]:
  with open(out/(Path(name).name+'-matches.csv'),'w',newline='') as o:
   w=csv.writer(o);w.writerow('offset blocks hits'.split())
   for p,b in arc(name):
    a=np.frombuffer(b,'<u4',len(b)//4)
    hits=collections.Counter(int(i) for i in a[lut[a&0xffffff]] if int(i) in vals)
    if hits:w.writerow([hex(p),','.join(f'{k:x}' for k,_,_ in blocks(b)[:15]),' '.join(f'{vals[k]}:{k:08x}:{n}' for k,n in hits.items())])
  print(name,flush=True)
