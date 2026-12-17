from pathlib import Path
import mmap,zlib,re,csv,struct,sys,collections,time
out=Path(__file__).parent
def streams(file,maximum=None):
 with open(file,'rb') as f,mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ) as b:
  view=memoryview(b)
  try:
   for m in re.compile(rb'\x78[\x01\xda\x9c\x5e]').finditer(b,0,maximum or len(b)):
    p=m.start()
    if p%16:continue
    try:
     z=zlib.decompressobj()
     v=z.decompress(view[p:p+65536],4<<20)
     if not z.eof:v+=z.decompress(view[p+65536:p+2097152],4<<20)
     if z.eof and len(v)>=32:yield p,v
    except zlib.error:pass
  finally:view.release()
if __name__=='__main__':
 for file in sys.argv[1:]:
  root=Path('../game')/file
  start=time.time()
  with open(out/(root.stem+'-index.csv'),'w',newline='') as o:
   w=csv.writer(o);w.writerow('offset length type first hash60'.split())
   for p,v in streams(root):
    w.writerow([hex(p),len(v),v[16:20].hex(),v[:4].hex(),v[96:100][::-1].hex()])
  print(file,round(time.time()-start,1),flush=True)
