"""Rotated production C/body-port/optimized prompt-input function timings."""
from pathlib import Path
import hashlib,json,os,statistics,subprocess,tempfile
root=Path(__file__).resolve().parents[1]
binaries={'c':root/'build/baseline/bin/nvim','first':root/'build/evaluator190-final-review/first-stage-nvim','optimized':root/'build/reovim/bin/nvim'}
offsets=(root/'build/prompt-input-contract/offsets.json').read_text()
raw={key:[] for key in binaries}
for sample in range(7):
    order=list(binaries);order=order[sample%3:]+order[:sample%3]
    for key in order:
        with tempfile.TemporaryDirectory(dir=root/'build') as directory:
            env=os.environ|{'VIMRUNTIME':str(root/'upstream/neovim/runtime'),'REOVIM_PROMPT_OFFSETS':offsets,'REOVIM_REPORT':directory+'/report','XDG_STATE_HOME':directory+'/state','XDG_CACHE_HOME':directory+'/cache'}
            command='lua local ok,e=xpcall(function() dofile('+json.dumps(str(root/"tests/prompt_final_bench.lua"), ensure_ascii=False)+') end,debug.traceback);if not ok then io.stderr:write(e);vim.cmd("cquit 1") end'
            result=subprocess.run([str(binaries[key]),'--headless','-u','NONE','-i','NONE','-c',command],env=env,capture_output=True,text=True,timeout=60)
            if result.returncode:raise RuntimeError(f'{key}: {result.stderr}')
            raw[key].append(json.loads(Path(directory+'/report').read_text()))
summary=[]
for i,row in enumerate(raw['c'][0]):
    medians={key:statistics.median(sample[i]['ns'] for sample in samples) for key,samples in raw.items()}
    summary.append({'label':row['label'],'lines':row['lines'],'bytes':row['bytes'],'median_ns':medians,'optimized_over_c':medians['optimized']/medians['c'],'optimized_over_first':medians['optimized']/medians['first'],'first_over_c':medians['first']/medians['c']})
report={'scope':'Production prompt_get_input with actual buffer/allocator host; includes common LuaJIT FFI loop and xfree. Seven rotated samples; setup and editor UI excluded. No whole-editor claim.','binaries':{key:{'path':str(path),'sha256':hashlib.sha256(path.read_bytes()).hexdigest()} for key,path in binaries.items()},'raw':raw,'summary':summary,'first_source':'e13d12a40672628ee324b772a1da744fefa55495','upstream':(root/'upstream/neovim/.upstream-revision').read_text().strip(),'driver_sha256':hashlib.sha256((root/'tests/prompt_final_bench.lua').read_bytes()).hexdigest(),'first_archive_sha256':hashlib.sha256((root/'build/evaluator190-final-review/first-stage.a').read_bytes()).hexdigest(),'final_archive_sha256':hashlib.sha256((root/'build/reovim/rust/release/libreovim_core.a').read_bytes()).hexdigest()}
(root/'build/evaluator190-final-review/functions.json').write_text(json.dumps(report,indent=2))
for row in summary:print(json.dumps(row))
