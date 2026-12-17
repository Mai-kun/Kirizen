from pathlib import Path
import struct,json,hashlib
def imports(b):
 def u(off):return struct.unpack_from('<I',b,off)[0]
 def h(off):return struct.unpack_from('<H',b,off)[0]
 p=u(60); opt=p+24
 assert h(p+4)==0x8664 and h(opt)==0x20b and h(opt+68)==2
 start=opt+h(p+20)
 def rva(addr):
  for i in range(h(p+6)):
   se=start+i*40
   off=addr-u(se+12)
   if 0<=off<u(se+16):return u(se+20)+off
  raise ValueError(addr)
 pos=rva(u(opt+120))
 while u(pos+12):
  name=rva(u(pos+12));yield b[name:b.index(0,name)].decode()
  pos+=20
for folder in ['control45','release']:
 for f in sorted((Path('target')/folder).glob('kirizen*.exe')):
  b=f.read_bytes()
  print(json.dumps(dict(folder=folder,exe=f.name,bytes=len(b),sha256=hashlib.sha256(b).hexdigest(),dlls=sorted(set(imports(b))))))
