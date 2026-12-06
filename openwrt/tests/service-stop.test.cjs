const {test}=require('node:test');
const assert=require('node:assert/strict');
const {spawn,spawnSync}=require('node:child_process');
const fs=require('node:fs');
const os=require('node:os');
const path=require('node:path');
// Exercise the real CLI, including its stop dispatch, against an owned child.
test('service stop terminates its tracked core and writes a stop marker',async()=>{
 const root=path.resolve(__dirname,'..','..');
 const build=spawnSync('cargo',['build','--quiet','--manifest-path',path.join(root,'openwrt/tungboxd/Cargo.toml')],{encoding:'utf8'});
 assert.equal(build.status,0,build.stderr);
 const dir=fs.mkdtempSync(path.join(os.tmpdir(),'tungbox-stop-'));
 fs.writeFileSync(path.join(dir,'run'),'import time\ntime.sleep(30)\n');
 const child=spawn('python3',['run','-c',path.join(dir,'sing-box.json')],{cwd:dir});
 const exited=new Promise(resolve=>child.once('exit',resolve));
 try{
  fs.writeFileSync(path.join(dir,'sing-box.pid'),String(child.pid));
  const result=spawnSync(path.join(root,'openwrt/tungboxd/target/debug/tungboxd'),['stop','--run-dir',dir],{encoding:'utf8',timeout:10000});
  assert.equal(result.status,0,result.stderr);
  assert.equal(fs.existsSync(path.join(dir,'sing-box.pid')),false);
  assert.equal(fs.existsSync(path.join(dir,'stopping')),true);
  assert.equal(await Promise.race([exited.then(()=>true),new Promise(r=>setTimeout(()=>r(false),500))]),true);
 }finally{child.kill();fs.rmSync(dir,{recursive:true,force:true});}
});

test('stop serializes with an in-flight core creation',async()=>{
 const root=path.resolve(__dirname,'..','..');
 const dir=fs.mkdtempSync(path.join(os.tmpdir(),'tungbox-stop-race-'));
 fs.writeFileSync(path.join(dir,'run'),'import time\ntime.sleep(30)\n');
 const code=`import fcntl,pathlib,subprocess,time,sys
p=pathlib.Path(sys.argv[1])
with open(p/'runtime.lock','w') as lock:
 fcntl.flock(lock,fcntl.LOCK_EX)
 print('locked',flush=True)
 time.sleep(.3)
 child=subprocess.Popen(['python3','run','-c',str(p/'sing-box.json')],cwd=p)
 (p/'sing-box.pid').write_text(str(child.pid))
 time.sleep(.1)
child.wait()
`;
 const worker=spawn('python3',['-c',code,dir]);
 const done=new Promise(r=>worker.once('exit',r));
 try{
  await new Promise((resolve,reject)=>{worker.stdout.once('data',resolve);worker.once('error',reject);});
  const r=spawnSync(path.join(root,'openwrt/tungboxd/target/debug/tungboxd'),['stop','--run-dir',dir],{encoding:'utf8',timeout:10000});
  assert.equal(r.status,0,r.stderr);
  assert.equal(fs.existsSync(path.join(dir,'sing-box.pid')),false);
  assert.equal(await Promise.race([done.then(()=>true),new Promise(r=>setTimeout(()=>r(false),1000))]),true);
 }finally{worker.kill();fs.rmSync(dir,{recursive:true,force:true});}
});
