"""Compare four production rendering functions directly, with controlled native callbacks, outside E2E."""
import argparse,hashlib,json,statistics,subprocess
from pathlib import Path
root=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser()
p.add_argument('--reference-archive',type=Path,required=True)
p.add_argument('--candidate-archive',type=Path,required=True)
a=p.parse_args()
archives={'reference':a.reference_archive.resolve(),'candidate':a.candidate_archive.resolve()}
native_archive=root/'build/reovim/rust/release/libreovim_core.a'
if hashlib.sha256(archives['candidate'].read_bytes()).digest()!=hashlib.sha256(native_archive.read_bytes()).digest():
    raise SystemExit('Candidate archive differs from the native build; run make build and use its linked archive.')
import re
source=(root/'tests/render_function_bench.c').read_text()
native=(root/'upstream/neovim/src/nvim/drawline.c').read_text()
end=native.index('} winlinevars_T;')+len('} winlinevars_T;')
start=native.rfind('typedef struct {',0,end)
source=source.replace('/* NATIVE_LINE_VARS */',native[start:end])
for file,struct,var,marker in [('drawline.rs','LineHost','h','LINE_CALLBACKS'),('ui.rs','UiHost','ui','UI_CALLBACKS'),('value/window.rs','WindowHost','wh','WINDOW_CALLBACKS')]:
    fields=(root/'crates/core/src'/file).read_text().split('pub struct '+struct+' {',1)[1].split('\n}',1)[0]
    names=re.findall(r'pub (\w+):\s*unsafe extern "C" fn',fields)
    assert names,struct
    source=source.replace('/* '+marker+' */','\n'.join(f'  {var}.{name} = (__typeof__({var}.{name}))unused;' for name in names))
generated_source=root/'build/render-function-bench.c'
generated_source.write_text(source)
binaries={}
for name,archive in archives.items():
    binary=root/'build'/('line-putchar-'+name)
    subprocess.run(['cc','-std=gnu11','-O3','-I/opt/homebrew/include',
        '-I'+str(root/'upstream/neovim/src'),'-I'+str(root/'build/reovim/src/nvim/auto'),
        '-I'+str(root/'build/reovim/include'),'-I'+str(root/'build/reovim/cmake.config'),
        str(generated_source),str(archive),'-o',str(binary)],check=True)
    binaries[name]=binary
report={'scope':'Production Rust line_putchar, draw_col_fill, ui_call_event (no Lua callbacks), and win_line_start; 10M calls per case,7 alternating samples. Controlled noinline callbacks and minimal live host storage isolate the function body/dispatch and buffer writes. Native Unicode decoding, remote UI serialization, LSP, terminal painting and physical input excluded. Compared with the initial b41f22e Rust port, not original C.',
        'benchmark_source_sha256':hashlib.sha256(source.encode()).hexdigest(),'samples':7,'archives':{n:{'path':str(v),'sha256':hashlib.sha256(v.read_bytes()).hexdigest()} for n,v in archives.items()},'raw':{n:[] for n in archives}}
for i in range(7):
    for name in (list(binaries) if i%2==0 else list(reversed(binaries))):
        row={}
        for line in subprocess.check_output([str(binaries[name])],text=True).splitlines():row.update(json.loads(line))
        report['raw'][name].append(row)
        print(name,i+1,row['ns_per_call'],flush=True)
assert len({r['checksum'] for rows in report['raw'].values() for r in rows})==1
report['median_ns']={n:statistics.median(r['ns_per_call'] for r in rows) for n,rows in report['raw'].items()}
report['fill_median_ns']={str(width):{n:statistics.median(r[f'fill_{width}_ns_per_call'] for r in rows) for n,rows in report['raw'].items()} for width in (1,2,4,40,160)}
report['fill_candidate_over_reference']={w:v['candidate']/v['reference'] for w,v in report['fill_median_ns'].items()}
for width in (1,2,4,40,160):assert len({r[f'fill_{width}_checksum'] for rows in report['raw'].values() for r in rows})==1
report['ui_event_median_ns']={n:statistics.median(r['ui_event_ns_per_call'] for r in rows) for n,rows in report['raw'].items()}
report['ui_event_candidate_over_reference']=report['ui_event_median_ns']['candidate']/report['ui_event_median_ns']['reference']
assert all(r['ui_event_log_calls']==r['iterations'] for rows in report['raw'].values() for r in rows)
report['row_start_median_ns']={str(width):{n:statistics.median(r[f'row_{width}_ns_per_call'] for r in rows) for n,rows in report['raw'].items()} for width in (40,120,160)}
report['row_start_candidate_over_reference']={w:v['candidate']/v['reference'] for w,v in report['row_start_median_ns'].items()}
for width in (40,120,160):assert len({r[f'row_{width}_checksum'] for rows in report['raw'].values() for r in rows})==1
report['candidate_over_reference']=report['median_ns']['candidate']/report['median_ns']['reference']
(root/'results/render-function-benchmark.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps({'line_putchar':report['median_ns'],'draw_col_fill':report['fill_median_ns'],'ui_call_event':report['ui_event_median_ns'],'win_line_start':report['row_start_median_ns']}))
