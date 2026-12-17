"""Run after policy.py with the local archive. No game files written."""
from wardrobes import *
src=Path('protagonist-swap-mod-main/source/src')
rules=dict(struct.iter_unpack('<IH',(src/'rules.bin').read_bytes()))
models=dict(struct.iter_unpack('<QB',(src/'population.bin').read_bytes()))
sets=load()
covered=rows('archive-coverage')
assert len(covered)==len(rules)
for row in covered:
 h=int(row['set'],16)
 g=row['garments'].lower().split(' | ')
 slot=lambda word:any(x.startswith(word+' ') for x in g)
 match=lambda bit,test:assertion(bool(rules[h]&(1<<bit))==bool(test), (row,bit))
 def assertion(ok,desc):
  if not ok:raise ValueError(desc)
 for bit in (0,8):match(bit,slot("tanktops") and not any('pullover hoodie' in n for n in g))
 for bit in (2,9):match(bit,slot("shorts"))
 match(4,slot("skirts") or slot("dress"))
 if slot("pants") or slot("shorts"):
  assert not rules[h]&0x1c00
 if rules[h]&2:assert any('crop' in x or 'tube top' in x for x in g if x.startswith(('tanktops ','tshirts ','shirts ','sweatshirts ')))
 if rules[h]&8:assert any(('swim' in x or 'bikini' in x) for x in g)
 if rules[h]&32:assert slot("bras") or slot("underwear")
 if rules[h]&0x400:assert any(x.startswith("underwear ") and 'swim' in x for x in g)
 if rules[h]&0x800:assert slot("underwear")
 if rules[h]&0x1000:assert not (slot("pants") or slot("shorts") or slot("skirts") or slot("dress") or slot("underwear"))
 if rules[h]&64:assert not slot("dress")
 if rules[h]&128:assert any(x for x in g)
for i in range(13):
 print('filter',i,sum((v>>i)&1 for v in rules.values()))
requests=set()
for mode in ['street','boat']:
 records=rows(mode+'-garments')
 own=set()
 for r in records:
  k=int(r['model_key'],16);kind=models.get(k,0);sex=kind&3
  h=int(r['archived_set'],16)
  if not kind or h not in rules: continue
  if r['eligible']=='1' and not rules[h]&(255 if sex==1 else 7936):own.add(k)
 for r in records:
  k=int(r['model_key'],16);kind=models.get(k,0);sex=kind&3;h=int(r['archived_set'],16)
  if not kind or h not in rules or len(sets[h])!=1:continue
  mask=rules[h]&(255 if sex==1 else 7936)
  if mask and not kind&4 and k not in own and int(r[mode+'_builds']):requests.add((sex,h,mask))
  if not mask and kind&16 and r['eligible']=='1':requests.add((sex,h,0))
with open(out/'garment-cases.bin','wb') as f:
 for sex,h,mask in sorted(requests):
  ps=sets[h][0][1]
  f.write(struct.pack('<IIII',sex,h,mask,len(ps)))
  for a,t,p,c in ps:f.write(struct.pack('<II',a,t))
print('distinct cases',Counter((sex,mask>0) for sex,h,mask in requests))
