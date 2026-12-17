"""Read only. From Mods run python NPC-Audit/wardrobes.py after archive_index.py."""
from lookup import *
from collections import Counter,defaultdict
def decode(b):
 B=blocks(b)
 def table(tag,stride):
  for k,i,n in B:
   if tag==k:
    assert n%stride==0 and i>=0 and i+n<=len(b)
    yield from range(i,i+n,stride)
 pieces={u(b,i):(u(b,i+4),u(b,i+24)) for i in table(0xf795e8ba,88)}
 sets={}
 for i in table(0xa9d57751,80):
  n=u(b,i+56)
  if not n:continue
  q=struct.unpack_from('<Q',b,i+64)[0]
  section=(q&4095)-1
  assert 0<=section<len(B)
  tag,base,size=B[section]
  off=q>>20
  assert tag==0x67e54cb2 and off+n*8<=size and base>=0 and base+size<=len(b)
  sets[u(b,i)]=list(struct.iter_unpack('<II',b[base+off:base+off+n*8]))
 return pieces,sets
def expand(h,pieces,sets,path=()):
 if h in path or len(path)>12:raise ValueError('recursive group')
 for a,t in sets[h]:
  if t==0 and a in sets:yield from expand(a,pieces,sets,path+(h,))
  elif a in pieces:
   parent,category=pieces[a]
   q=parent
   for _ in range(10):
    if category or not q or q not in pieces:break
    q,category=pieces[q]
   yield a,t,parent,category
  else:yield a,t,0,0
def load():
 looks=defaultdict(list);issues=[];total=0
 f=open('../game/packs.rpf','rb')
 index=rows('packs-index')
 for ix,x in enumerate(index):
  if x['type']!='30445250':continue
  p=int(x['offset'],16)
  b=fetch(f,p)
  end=u(b,56)-0x50000000+16*(u(b,76)&65535) if len(b)>=80 else 0
  if not 0<end<16777216:continue
  end=max([end]+[i+n for _,i,n in blocks(b)])
  for chunk in index[ix+1:ix+9]:
   if end<=len(b) or chunk['type']=='30445250':break
   b+=fetch(f,int(chunk['offset'],16))
   end=max([end]+[i+n for _,i,n in blocks(b)])
  if not any(k==0xa9d57751 for k,_,_ in blocks(b)):continue
  try:
   pieces,sets=decode(b)
   if p==0x3c74010:
    assert [a for a,_ in sets[0xef2cc1a4]][9:13]==[0xce4dee0e,0xb6eb5ca8,0xc4f3abea,0x72c83830]
   for h in sets:
    looks[h].append((p,list(expand(h,pieces,sets))))
   total+=1
  except (AssertionError,IndexError,ValueError,struct.error) as e:issues.append((hex(p),type(e).__name__))
 print('decoded',total,'sets',len(looks),'issues',len(issues),issues[:3])
 return looks
if __name__=='__main__':
 looks=load()

 print(Counter(len(looks[int(x['second_word'],16)]) for x in rows('street-looks')))
