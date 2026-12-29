"""Lists what the app is built from: python assets/notices.py THIRD-PARTY.txt"""
import json,subprocess,sys,pathlib,collections
m=json.loads(subprocess.run(['cargo','metadata','--format-version','1','--locked','--filter-platform','x86_64-pc-windows-msvc'],capture_output=True,check=True).stdout)
pk={p['id']:p for p in m['packages']};nodes={n['id']:n for n in m['resolve']['nodes']}
seen=set();todo=[m['resolve']['root']]
while todo:
    i=todo.pop()
    if i in seen: continue
    seen.add(i)
    todo+=[d['pkg'] for d in nodes[i]['deps'] if any(k['kind'] is None for k in d['dep_kinds'])]
texts=collections.OrderedDict();out=['Sortiescope includes the software below.\n'];bare=[]
for p in sorted((pk[i] for i in seen),key=lambda p:p['name']):
    if p['name']=='sortiescope': continue
    out.append(f"{p['name']} {p['version']} - {p['license']} - {p['repository'] or ''}")
    d=pathlib.Path(p['manifest_path']).parent
    fs=[f for f in d.rglob('*') if f.is_file() and f.suffix.lower() not in('.rs','.py') and any(k in f.name.lower() for k in('license','licence','copying','notice','ofl','ufl'))]
    if not fs: bare.append((p['name'],p['license']))
    for f in fs: texts.setdefault(f.read_text('utf-8','replace').strip(),[]).append(p['name'])
for f in('assets/Inter-OFL.txt','assets/SpaceGrotesk-OFL.txt'): texts.setdefault(open(f,encoding='utf-8').read().strip(),[]).append(f[7:-8]+' font')
for t,n in texts.items(): out.append('\n'+'='*78+'\n'+', '.join(sorted(set(n)))+'\n'+'-'*78+'\n'+t)
open(sys.argv[1],'w',encoding='utf-8').write('\n'.join(out)+'\n')
print(len(seen)-1,'crates',len(texts),'texts; no file:',bare);print(collections.Counter(pk[i]['license'] for i in seen))
