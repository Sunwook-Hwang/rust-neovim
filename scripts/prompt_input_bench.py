"""Rotated production C/body-port/optimized prompt-input function timings."""
from pathlib import Path
import hashlib,json,os,statistics,subprocess,tempfile
root=Path(__file__).resolve().parents[1]
binaries={'c':root/'build/baseline/bin/nvim','body':root/'build/evaluator-first-stage-reference/body-phase-nvim','optimized':root/'build/reovim/bin/nvim'}
offsets=(root/'build/prompt-input-contract/offsets.json').read_text()
raw={key:[] for key in binaries}
for sample in range(7):
    order=list(binaries);order=order[sample%3:]+order[:sample%3]
    for key in order:
        with tempfile.TemporaryDirectory(dir=root/'build') as directory:
            env=os.environ|{'VIMRUNTIME':str(root/'upstream/neovim/runtime'),'REOVIM_PROMPT_OFFSETS':offsets,'REOVIM_REPORT':directory+'/report','XDG_STATE_HOME':directory+'/state','XDG_CACHE_HOME':directory+'/cache'}
            command='lua dofile('+json.dumps(str(root/'tests/prompt_input_bench.lua'), ensure_ascii=False)+')'
            result=subprocess.run([str(binaries[key]),'--headless','-u','NONE','-i','NONE','-c',command],env=env,capture_output=True,text=True,timeout=60)
            if result.returncode:raise RuntimeError(f'{key}: {result.stderr}')
            raw[key].append(json.loads(Path(directory+'/report').read_text()))
summary=[]
for i,row in enumerate(raw['c'][0]):
    medians={key:statistics.median(sample[i]['ns'] for sample in samples) for key,samples in raw.items()}
    summary.append({'lines':row['lines'],'bytes':row['bytes'],'median_ns':medians,'optimized_over_c':medians['optimized']/medians['c'],'optimized_over_body':medians['optimized']/medians['body']})
report={'scope':'Production prompt_get_input with actual buffer/allocator host; includes common LuaJIT FFI loop and xfree. Seven rotated samples; setup and editor UI excluded. No whole-editor claim.','binaries':{key:{'path':str(path),'sha256':hashlib.sha256(path.read_bytes()).hexdigest()} for key,path in binaries.items()},'raw':raw,'summary':summary}
(root/'build/prompt-input-contract/performance.json').write_text(json.dumps(report,indent=2))
for row in summary:print(json.dumps(row))
