# Builds assets/ja.dict (word -> reading, cost, kind) from the IPADIC data in the npm package kuromoji 0.1.2.
# Run in the folder where that package was unpacked: python3 -I make_ja_dict.py
import gzip,struct,zlib,collections
d='package/dict/'
tid=gzip.open(d+'tid.dat.gz').read(); pos=gzip.open(d+'tid_pos.dat.gz').read()
best={}; n=0; kinds=collections.Counter()
for o in range(0,len(tid)-9,10):
    l,r,c,p=struct.unpack_from('<HHhI',tid,o)
    e=pos.find(b'\0',p); f=pos[p:e].decode('utf8','ignore').split(',')
    if len(f)<9 or not f[0]: continue
    n+=1
    s,p1,p2,p3=f[0],f[1],f[2],f[3]; rd=f[-2]
    if rd=='*' or not rd: continue
    if p2=='固有名詞' and p3!='地域': continue
    if p2=='固有名詞': c+=3000
    if any(ord(ch)<0x3000 or ord(ch)>=0xff00 for ch in s): continue
    kinds[p1]+=1
    k = 1 if p1=='助詞' else 2 if p1=='助動詞' else 0
    if s not in best or c<best[s][0]: best[s]=(c,rd,k)
print(n,len(best),kinds)
kata=lambda s:''.join(chr(ord(c)+0x60) if 0x3041<=ord(c)<=0x3096 else c for c in s)
has=lambda s:any(0x4e00<=ord(c)<=0x9fff or c in '々〆' for c in s)
out=[];prev=''
for s in sorted(best):
    c,rd,k=best[s]
    if len(s)>8: continue
    out.append((s,rd if has(s) else '',c,k))
print(len(out))
b=bytearray();prev=''
for s,rd,c,k in out:
    i=0
    while i<len(prev) and i<len(s) and prev[i]==s[i] and i<30:i+=1
    b+=bytes([i])+s[i:].encode()+b'\t'+''.join(chr(ord(x)-0x3000) if 0x3000<=ord(x)<0x3100 else x for x in rd).encode('latin1','replace')+b'\t'+bytes([max(0,min(255,(c+3000)//64)),k]); prev=s
open('ja.dict','wb').write(zlib.compress(bytes(b),9))
print(len(b),len(zlib.compress(bytes(b),9)))
