"""From Mods: python NPC-Audit/policy.py. Offline only, local build 1.0.2.1."""
from population import *
from wardrobes import load
src=Path('protagonist-swap-mod-main/source/src')
def csvout(name,fields,records):
 with (out/(name+'.csv')).open('w',newline='',encoding='utf-8-sig') as fp:
  w=csv.writer(fp);w.writerow(fields.split());w.writerows(records)
garments=rows('pieces')
names=defaultdict(set);slots={}
for r in garments:
 c=int(r['category'],16); slots[c]=r['slot']
 names[c,int(r['item'],16)].add(r['name'])
slots[jo('bras')]='bras'
def rate(slot,name):
 if slot not in 'pants shorts skirts shirts tshirts sweatshirts jackets hoodies tanktops bras underwear dress'.split():return 'other'
 if slot=='pants' and re.search(r'\b(pants|leggings)\b',name,re.I) and not re.search('shorts|torn|ripped|mesh|sheer|cutout|fishnet',name,re.I):return 'bottom'
 if slot=='tanktops' or re.search('crop|tank|camisole|bandeau|knotted|mini dress|sleeveless|bikini|strapless|halter|cutout|mesh|sheer|tube top|open |ripped|torn',name,re.I):return 'avoid'
 if slot in ['shirts','tshirts','sweatshirts'] and re.search(r'\b(shirt|t-shirt|sweatshirt|long sleeve top)\b',name,re.I):return 'top'
 return 'review'
csvout('catalog-review','item category gender slot name female_rule male_lower',([r[k] for k in 'item category gender slot name'.split()]+[rate(r['slot'],r['name']),int(r['slot'] in ('shorts','pants'))] for r in garments))
def restrictions(clothes):
 # Flags describe exposed layers only. A bikini under a shirt and pants has no effect.
 groups=defaultdict(list)
 for slot,rule,label in clothes:groups[slot].append((rule,label.lower()))
 one=bool(groups['dress'])
 tops=sum((groups[x] for x in ['shirts','tshirts','sweatshirts','tanktops']),[])
 bottoms=groups['pants']+groups['shorts']+groups['skirts']
 layers=groups['jackets']+groups['hoodies']
 swim=lambda pairs:any(re.search('bikini|swimwear|swimsuit|swim brief',n) for r,n in pairs)
 crop=lambda pairs:any(re.search('crop|tube top',n) for r,n in pairs)
 # Women: tank, crop, shorts, bikini, skirt/dress, underwear, missing, uncertain.
 # Men: tank, shorts, swim briefs, underwear, missing lower garment.
 f=m=0
 # The two paired bikini + shirt sets cannot be confirmed closed from labels.
 if swim(groups['bras']) and groups['shirts'] and not layers:f|=128
 # A pullover covers the underlayer. An open jacket does not establish coverage.
 pullover=any('pullover hoodie' in n for _,n in layers)
 if pullover:
  tops=[('top','pullover hoodie')]
 if groups['tanktops'] and not pullover:f|=1;m|=1
 if crop(tops):f|=2
 if groups['shorts']:f|=4;m|=2
 if one or groups['skirts']:f|=16
 if not tops and not one:
  if layers:f|=128
  elif groups['bras']:f|=8 if swim(groups['bras']) or (any(n.startswith('0x') for _,n in groups['bras']) and swim(groups['underwear'])) else 32
  else:f|=64
 elif not one and not f&3 and (len(tops)!=1 or tops[0][0]!='top'):f|=128
 if not bottoms and not one:
  if groups['underwear']:
   if swim(groups['underwear']) or (any(n.startswith('0x') for _,n in groups['underwear']) and swim(groups['bras'])):f|=8;m|=4 if swim(groups['underwear']) else 8
   else:f|=32;m|=8
  else:f|=64;m|=16
 elif not one and not f&20 and (len(bottoms)!=1 or bottoms[0][0]!='bottom'):f|=128
 return f|(m<<8)
# Preserve the requested style when scripted looks need garment substitution.
# Low two bits mean that this outfit supplies a standard shared shirt or pants.
def attributes(clothing,parts):
 text=" ".join(label.lower() for slot,rule,label in clothing)
 kinds={slot for slot,rule,label in clothing}
 common=0
 for slot,rule,label in clothing:
  if slot=='dress':kinds.add('shirts')
 for a,t,p,c in parts:
  if t!=0x44e21c90:continue
  label=next((next(iter(names[c,i])) for i in (a,p) if len(names[c,i])==1),'')
  rule=rate(slots.get(c,''),label)
  common|={'top':1,'bottom':2}.get(rule,0)
 return common | (4 if 'shirts' in kinds else 0) | (8 if 'tshirts' in kinds or 'tanktops' in kinds else 0) | (16 if 'sweatshirts' in kinds or 'jackets' in kinds else 0) | (32 if 'denim' in text else 0) | (64 if re.search('cargo|tactical|uniform',text) else 0) | (128 if re.search('dress shirt|dress pants|suit jacket|cocktail',text) else 0)
attrs={}
sets=load();policy={};audit=[];items=set();shared={};rules={}
parts=defaultdict(set)
def inspect_set(pieces):
 clothing=[];anchor=[0,0]
 for a,t,p,c in pieces:
  slot=slots.get(c,'')
  label=next((next(iter(names[c,i])) for i in (a,p) if len(names[c,i])==1),'')
  if slot=='pants' and re.search(r'\bshorts\b',label,re.I):slot='shorts'
  if slot in ('shirts','tshirts') and re.search(r'\b(tank|racerback)\b',label,re.I):slot='tanktops'
  rule=rate(slot,label)
  if rule in ('top','bottom'):anchor[int(rule=='bottom')]=a
  # Codes for garment-only changes. Keep mixed/ambiguous component IDs out.
  code={'shorts':5,'skirts':6,'dress':7,'bras':8,'underwear':9,'jackets':10,'hoodies':10}.get(slot,0)
  if slot in ('tanktops','shirts','tshirts','sweatshirts'):
   code=1 if rule=='top' else 2 if slot=='tanktops' else 3
  if slot=='pants':code=4 if rule=='bottom' else 11
  if code:parts[(t,a)].add(code)
  if rule!='other':
   clothing.append((slot,rule,label or hex(a)))
   items.add((hex(c),hex(a),slot,label,rule))
 return clothing,anchor
duplicates=[]
for h,refs in sorted(sets.items()):
 analyzed=[inspect_set(pieces) for pack,pieces in refs]
 if len(refs)!=1:
  variants={restrictions(c) for c,a in analyzed}
  duplicates.append([hex(h),len(refs),len(variants),' '.join(map(hex,sorted(variants)))])
  # Only use a shared classification if every source agrees.
  if len(variants)!=1:continue
 pack,pieces=refs[0]
 clothing,anchor=analyzed[0]
 tops=[r for s,r,n in clothing if s in ('tshirts','shirts','sweatshirts','tanktops')]
 bottoms=[r for s,r,n in clothing if s in ('shorts','pants','skirts')]
 ss={s for s,r,n in clothing}
 rules[h]=restrictions(clothing)
 if len(refs)==1:attrs[h]=attributes(clothing,pieces)
 male=not (rules[h]&0x1c00)
 female=not (rules[h]&255)
 flags=int(female)+2*male+4*bool(ss.intersection({'sweatshirts','jackets','hoodies'}))+8*bool('shorts' in ss)
 if female or male:policy[h]=flags
 if any(anchor) and len(refs)==1:shared[h]=anchor
 audit.append((hex(pack),hex(h),int(female),int(male),' | '.join(s+' '+n for s,r,n in clothing)))
csvout('shared-id-review','set references distinct_masks masks',duplicates)
print('shared IDs',len(duplicates),'conflicting',sum(x[2]>1 for x in duplicates))
csvout('archive-coverage','pack set female_candidate male_lower garments',audit)
csvout('archive-items','category id slot label female_rule',sorted(items))
with (src/'style.bin').open('wb') as fp:
 for h,v in sorted(attrs.items()):fp.write(struct.pack('<IB',h,v))
with (src/'parts.bin').open('wb') as fp:
 for (lib,item),codes in sorted(parts.items()):
  if len(codes)==1:fp.write(struct.pack('<IIB',item,lib,next(iter(codes))))
print('garment keys',len(parts),'ambiguous',sum(len(v)>1 for v in parts.values()))
tags=defaultdict(set)
for pos,k,d in population():tags[k].update(d.get(80,[]))
models=[]
for r in rows('npc-map'):
 k=int(r['key'],16);g=r['gender_hint'];m=r['model']
 if g not in ('F','M'):
  hints=[gender for gender,tag in [('F','female'),('M','male')] if jo(tag) in tags[k]]
  if len(hints)!=1:continue
  g=hints[0]
 generic=not m and r['catalog_label'].startswith(('Leonida Civilian','Tourist (','Athletic Local (','Eccentric Local (','Angler ('))
 ambient=m.startswith(('a_f_','a_m_')) or generic
 risk=bool(tags[k]&{jo('swimwear'),jo('nudist'),jo('beach')})
 donor=(generic or (m.startswith(('a_f_','a_m_')) and any(word in m for word in ('genpop','tourist','streetwear','casual')))) and not risk
 models.append((k,(1 if g=='F' else 2)+4*ambient+16*donor))
known={int(r['model_key'],16) for r in rows('street-looks')+rows('boat-looks')}
# Warm the known, working civilian wardrobes before high-frequency or mission actors.
first=[0x1004a37eaecc10a3,0xe4e40736e366d491,0x3586da97eccb1157,0xac9a0a25b567aab7,0x95460bfdb3907738]
models.sort(key=lambda row:(first.index(row[0]) if row[0] in first else len(first),row[0] not in known,not bool(row[1]&16),row[0]))
print('sets',len(audit),'items',len(items),'models',len(models),'candidate F/M',sum(r[2] for r in audit),sum(r[3] for r in audit))
for mode in ('street','boat'):
 data=rows(mode+'-garments');counts=Counter();pools=Counter();model=dict(models)
 for x in data:
  k=int(x['model_key'],16);g=model.get(k,0);f=policy.get(int(x['archived_set'],16),0)
  if f&g&3 and x['eligible']=='1':pools[k]+=1
 for x in data:
  k=int(x['model_key'],16);g=model.get(k,0);f=policy.get(int(x['archived_set'],16),0)
  counts[x['gender_hint'],'keep' if f&g&3 else 'same' if pools[k] else 'ambient' if g&4 else 'unresolved']+=int(x[mode+'_builds'])
 print(mode,counts,'donors',[(hex(k),v) for k,v in pools.items() if model[k]&17==17])
with (src/'rules.bin').open('wb') as fp:
 for h,mask in rules.items():fp.write(struct.pack('<IH',h,mask))
with (src/'coverage.bin').open('wb') as fp:
 for h,flags in policy.items():fp.write(struct.pack('<IB',h,flags))
with (src/'shared.bin').open('wb') as fp:
 for h,(a,b) in shared.items():fp.write(struct.pack('<III',h,a,b))
with (src/'population.bin').open('wb') as fp:
 for k,flags in models:fp.write(struct.pack('<QB',k,flags))
# Compact regression fixtures. Replay original builds with their captured slot tables.
logs=rows('boat-session')
for mode,area in [('street','Street'),('boat','Beach')]:
 data=rows(mode+'-looks')
 keys={r['model_key'][2:] for r in data}
 filing={x['model_key']:int(x['details'][9:17],16) for x in logs if x['event']=='wardrobe'}
 with (out/(mode+'-replay.bin')).open('wb') as fp:
  for x in data:
   k=x['model_key'][2:]
   fp.write(struct.pack('<QIIIBI',int(k,16),filing[k],int(x['base_id'],16),int(x['second_word'],16),int(x['eligibility_byte']),int(x['related_count'])))
 with (out/(mode+'-builds.bin')).open('wb') as fp:
  for x in (rows('street-2026-12-14') if mode=='street' else logs):
   if x['area']==area and x['event']=='build' and x['model_key'] in keys:
    fp.write(struct.pack('<QIII',*[int(x[k],16) for k in ['model_key','look_id','filing','flags']]))

