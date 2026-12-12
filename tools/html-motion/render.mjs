// Trusted reviewed local HTML only. Chrome is unsandboxed, not hostile-input isolation.
import fs from 'node:fs';import path from 'node:path';import {pathToFileURL,fileURLToPath} from 'node:url';import {createRequire} from 'node:module';import {spawnSync} from 'node:child_process';import crypto from 'node:crypto';
const hash=b=>crypto.createHash('sha256').update(b).digest('hex');let run,state,browser,timer;
const save=()=>{if(run&&state)fs.writeFileSync(path.join(run,'state.json'),JSON.stringify(state,null,2))};
try{
 const args={},allowed=['input','output','seconds','width','height','fps'];for(let i=2;i<process.argv.length;i+=2){const k=process.argv[i]?.slice(2);if(!process.argv[i]?.startsWith('--')||!allowed.includes(k)||k in args||!process.argv[i+1])throw Error('Unknown/duplicate option or missing value');args[k]=process.argv[i+1]}
 if(!args.input||!args.output)throw Error('Use --input local.html --output existing-folder --seconds N');
 const input=path.resolve(args.input),out=path.resolve(args.output),seconds=Number(args.seconds??2),width=Number(args.width??960),height=Number(args.height??540),fps=Number(args.fps??24);
 if(!Number.isInteger(seconds)||seconds<1||seconds>10||!Number.isInteger(fps)||![24,30].includes(fps)||![960,1080,1920].includes(width)||![540,1080,1920].includes(height))throw Error('QA bounds:1..10 whole seconds,24/30fps,960/1080/1920width,540/1080/1920height');
 if(!fs.existsSync(input)||!fs.existsSync(out)||!fs.statSync(out).isDirectory()||!fs.lstatSync(input).isFile()||!input.endsWith('.html'))throw Error('Choose regular local HTML and existing output folder');
 const base=fs.realpathSync(path.dirname(input)),runtime=process.env.ELMOHAMDY_HTML_RUNTIME,chrome=process.env.ELMOHAMDY_CHROME||'/usr/bin/google-chrome';
 if(!runtime||!fs.existsSync(path.join(runtime,'node_modules/puppeteer'))||!fs.existsSync(chrome))throw Error('Existing reviewed Puppeteer runtime and Chrome required. No installs.');
 const puppeteer=createRequire(import.meta.url)(path.join(runtime,'node_modules/puppeteer'));
 const env={...process.env};for(const k of ['NODE_OPTIONS','NODE_PATH','LD_PRELOAD','LD_LIBRARY_PATH','TMPDIR'])delete env[k];
 run=path.join(out,'studio-html-'+Date.now()+'-'+crypto.randomBytes(4).toString('hex'));fs.mkdirSync(run);fs.mkdirSync(path.join(run,'frames'));fs.mkdirSync(path.join(run,'assets'));
 if(fs.statSync(input).size>20*1024*1024)throw Error('HTML exceeds20MB');const original=fs.readFileSync(input);fs.writeFileSync(path.join(run,'source.html'),original);
 if(hash(fs.readFileSync(path.join(run,'source.html')))!==hash(original))throw Error('HTML snapshot hash mismatch');
 state={status:'preparing',input,seconds,width,height,fps,source_sha256:hash(original),blockedRequests:[],dependencies:[],errors:[],trust:'Reviewed local HTML only; unsandboxed Chrome, not network isolation'};save();
 let totalBytes=0;const seen=new Map();
 browser=await puppeteer.launch({env,protocolTimeout:30000,executablePath:chrome,headless:true,args:['--no-sandbox','--disable-dev-shm-usage']});timer=setTimeout(()=>{state.errors.push('Overall180second capture deadline');browser?.close().catch(()=>{})},180000);
 const page=await browser.newPage();page.setDefaultTimeout(15000);await page.setViewport({width,height,deviceScaleFactor:1});
 page.on('request',async r=>{try{
  const url=r.url();if(url.startsWith('file:')){
   const local=fileURLToPath(new URL(url)),real=fs.realpathSync(local),rel=path.relative(base,real),stat=fs.lstatSync(local);
   if(rel.startsWith('..'+path.sep)||rel==='..'||path.isAbsolute(rel)||!stat.isFile()||stat.isSymbolicLink()||stat.size>20*1024*1024)throw Error('Local dependency outside source folder, nonregular or over20MB');
   const bytes=fs.readFileSync(real),digest=hash(bytes);if(seen.has(real)&&seen.get(real)!==digest)throw Error('Dependency changed during capture');
   if(!seen.has(real)){totalBytes+=bytes.length;if(totalBytes>100*1024*1024)throw Error('Loaded dependency total exceeds100MB');seen.set(real,digest);fs.writeFileSync(path.join(run,'assets',digest+path.extname(real)),bytes);state.dependencies.push({path:real,sha256:digest,bytes:bytes.length})}
  }else if(!/^(data:|blob:|about:)/i.test(url))throw Error('Nonlocal request blocked');
  await r.continue();
 }catch(e){state.blockedRequests.push(r.url());state.errors.push(String(e));try{await r.abort()}catch{}}});
 page.on('pageerror',e=>state.errors.push(e.message));await page.setRequestInterception(true);
 await page.goto(pathToFileURL(input).href+'?clean=1',{waitUntil:'load',timeout:15000});save();if(state.errors.length)throw Error(state.errors.join('; '));
 await page.evaluate(()=>document.fonts.ready);await page.waitForFunction('typeof window.seek === "function" || (window.OPENER && window.OPENER.ready && (typeof window.OPENER.seek === "function" || typeof window.OPENER.seekFrame === "function"))',{timeout:15000});
 state.status='rendering';save();const frameHashes=new Set();
 for(let i=0;i<seconds*fps;i++){
  await page.evaluate(async t=>{if(window.OPENER?.seekFrame)await window.OPENER.seekFrame(t);else if(window.OPENER?.seek)await window.OPENER.seek(t);else await window.seek(t);await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))},i/fps);
  const b=await page.screenshot({path:path.join(run,'frames',String(i).padStart(5,'0')+'.png')});frameHashes.add(hash(b));if(state.errors.length)throw Error(state.errors.join('; '));
 }
 await browser.close();browser=null;clearTimeout(timer);if(state.blockedRequests.length)throw Error('Nonlocal dependencies blocked');if(frameHashes.size<2)throw Error('No visible animation detected; static frames retained');
 for(const [p,digest] of seen)if(hash(fs.readFileSync(p))!==digest)throw Error('Source/dependency changed during capture');if(hash(fs.readFileSync(input))!==state.source_sha256)throw Error('HTML changed during capture');
 const encode=spawnSync('ffmpeg',['-v','error','-threads','1','-framerate',String(fps),'-i',path.join(run,'frames','%05d.png'),'-c:v','libx264','-threads','1','-pix_fmt','yuv420p',path.join(run,'render.mp4')],{encoding:'utf8',timeout:120000,env});fs.writeFileSync(path.join(run,'encode.log'),encode.stderr||'');if(encode.status!==0)throw Error('Encoder failed');
 const probe=spawnSync('ffprobe',['-v','error','-show_streams','-show_format','-of','json',path.join(run,'render.mp4')],{encoding:'utf8',timeout:30000,env});if(probe.status!==0)throw Error('Output probe failed');const info=JSON.parse(probe.stdout);fs.writeFileSync(path.join(run,'probe.json'),probe.stdout);const v=info.streams.find(x=>x.codec_type==='video');const rate=x=>{const [a,b]=String(x).split('/').map(Number);return a/b};
 if(v?.width!==width||v?.height!==height||v?.codec_name!=='h264'||rate(v.avg_frame_rate)!==fps||rate(v.r_frame_rate)!==fps||!Number.isFinite(Number(v.duration))||Math.abs(Number(v.duration)-seconds)>.1||!Number.isFinite(Number(info.format.duration))||Math.abs(Number(info.format.duration)-seconds)>.1||Number(v.nb_frames)!==seconds*fps)throw Error('Output validation failed');
 const decode=spawnSync('ffmpeg',['-v','error','-i',path.join(run,'render.mp4'),'-f','null','-'],{encoding:'utf8',timeout:30000,env});fs.writeFileSync(path.join(run,'decode.log'),decode.stderr||'');if(decode.status!==0)throw Error('Full decode failed');
 state.distinct_frames=frameHashes.size;state.status='validated';save();console.log(JSON.stringify({ok:true,run,output:path.join(run,'render.mp4'),audio:'none: silent HTML QA'}));
}catch(e){if(state){state.status='failed';state.error=String(e);try{save()}catch{}}console.error(String(e)+(run?'; retained evidence: '+run:''));process.exitCode=1}finally{clearTimeout(timer);if(browser)await browser.close().catch(()=>{})}
