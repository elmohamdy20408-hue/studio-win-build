#!/usr/bin/env python3
"""Bounded local export. Separate runs preserve source snapshots and evidence."""
import argparse
from fractions import Fraction
import hashlib
import json
import math
import os
import pathlib
import shutil
import subprocess
import sys
import time
import uuid

ROOT = pathlib.Path(__file__).resolve().parent


def probe(path):
    try:
        result = subprocess.run(['ffprobe', '-v', 'error', '-show_streams', '-show_format', '-of', 'json', str(path)], capture_output=True, text=True, encoding='utf-8', errors='replace', timeout=30)
        if result.returncode:
            raise ValueError('Media cannot be read: ' + str(path))
        return json.loads(result.stdout)
    except subprocess.TimeoutExpired:
        raise ValueError('Media inspection timed out: ' + str(path))


def stream_seconds(stream):
    try:
        if stream.get('duration') not in (None, 'N/A'):
            value = float(stream['duration'])
        elif stream.get('duration_ts') is not None and stream.get('time_base'):
            value = float(stream['duration_ts'] * Fraction(stream['time_base']))
        else:
            return None
        return value if math.isfinite(value) and value >= 0 else None
    except (ValueError, TypeError, ZeroDivisionError):
        return None


def frame_rate(stream):
    try:
        return Fraction(stream.get('avg_frame_rate', '0/1'))
    except (ValueError, TypeError, ZeroDivisionError):
        raise ValueError('Export frame rate cannot be verified')


def snapshot(source, target):
    original = pathlib.Path(source).expanduser()
    if original.is_symlink() or not original.is_file():
        raise ValueError('Source must be a regular file: ' + str(original))
    before = original.stat()
    with original.open('rb') as src, target.open('xb') as dst:
        shutil.copyfileobj(src, dst)
    after = original.stat()
    if (before.st_ino, before.st_size, before.st_mtime_ns) != (after.st_ino, after.st_size, after.st_mtime_ns):
        raise ValueError('Source changed while being copied; partial snapshot retained')
    digest = hashlib.sha256()
    with target.open('rb') as saved:
        for block in iter(lambda: saved.read(1024 * 1024), b''):
            digest.update(block)
    return {'path': str(original.resolve()), 'bytes': target.stat().st_size, 'sha256': digest.hexdigest()}


def validate_output(info, seconds, has_audio):
    streams = info.get('streams', [])
    video = next((s for s in streams if s.get('codec_type') == 'video' and not s.get('disposition', {}).get('attached_pic')), {})
    if video.get('width') != 1080 or video.get('height') != 1920 or video.get('codec_name') != 'h264' or frame_rate(video) != 30:
        raise ValueError('Export must be 1080x1920 H.264 at 30fps')
    duration = stream_seconds(info.get('format', {}))
    if duration is None or abs(duration - seconds) > .15:
        raise ValueError('Export duration is incorrect')
    picture_seconds = stream_seconds(video)
    if picture_seconds is None or abs(picture_seconds-seconds) > .15 or int(video.get('nb_frames', -1)) != seconds*30:
        raise ValueError('Export picture duration or frame count is incorrect')
    if has_audio:
        audio = next((s for s in streams if s.get('codec_type') == 'audio'), None)
        if audio is None or stream_seconds(audio) is None or stream_seconds(audio) + .15 < seconds:
            raise ValueError('Export audio is missing, too short or unverifiable')


def render(args):
    if not 1 <= args.seconds <= 44:
        raise ValueError('Duration must be 1 to 44 seconds')
    if not args.title.strip() or len(args.title) > 40 or len(args.subtitle) > 2000:
        raise ValueError('Title is required (40 characters maximum); cards maximum 2000')
    if any(len(line) > 45 for line in args.subtitle.splitlines()):
        raise ValueError('Each card must be 45 characters or fewer')
    runtime = pathlib.Path(os.environ.get('ELMOHAMDY_REMOTION_RUNTIME', str(ROOT / 'runtime'))).resolve()
    cli = runtime / 'node_modules/.bin/remotion'
    if not cli.is_file():
        raise ValueError('Remotion runtime missing. Run the documented local setup first.')
    chrome = os.environ.get('ELMOHAMDY_CHROME') or next((shutil.which(n) for n in ['google-chrome', 'chromium', 'chromium-browser'] if shutil.which(n)), None)
    if not chrome or not pathlib.Path(chrome).is_file():
        raise ValueError('Chrome/Chromium missing; export was not started')
    parent = pathlib.Path(args.output).expanduser().resolve()
    if not parent.is_dir():
        raise ValueError('Choose an existing export folder')
    if not (ROOT / 'Cairo.ttf').is_file():
        raise ValueError('Bundled Cairo font missing')
    run = parent / ('studio-motion-' + time.strftime('%Y%m%d-%H%M%S') + '-' + uuid.uuid4().hex[:8])
    run.mkdir()
    public = run / 'public'
    public.mkdir()
    state = {'status': 'preparing', 'seconds': args.seconds, 'sources': {}}
    def save():
        (run / 'state.json').write_text(json.dumps(state, ensure_ascii=False, indent=2), encoding='utf-8')
    save()
    try:
        has_audio = False
        if args.video:
            state['sources']['video'] = snapshot(args.video, public / 'source.mp4')
            data = probe(public / 'source.mp4')
            videos = [s for s in data['streams'] if s.get('codec_type') == 'video' and not s.get('disposition', {}).get('attached_pic')]
            if not videos:
                raise ValueError('Source has no picture stream')
            duration = stream_seconds(videos[0])
            if duration is None or duration < args.seconds - .001:
                raise ValueError('Picture duration is shorter than requested or unverifiable')
            audio = next((s for s in data['streams'] if s.get('codec_type') == 'audio'), None)
            has_audio = audio is not None
            if has_audio and (stream_seconds(audio) is None or stream_seconds(audio) + .05 < args.seconds):
                raise ValueError('Source audio is too short or its duration cannot be verified')
            frames = public / 'frames'
            frames.mkdir()
            with (run / 'decode.log').open('w') as log:
                decoded = subprocess.run(['ffmpeg', '-v', 'error', '-threads', '1', '-i', str(public / 'source.mp4'), '-t', str(args.seconds), '-vf', 'fps=30,scale=540:960:force_original_aspect_ratio=decrease', '-q:v', '3', str(frames / '%05d.jpg')], stdout=log, stderr=subprocess.STDOUT, timeout=600)
            if decoded.returncode:
                raise ValueError('Video preparation failed; see decode.log')
            if len(list(frames.glob('*.jpg'))) != args.seconds * 30:
                raise ValueError('Video preparation produced the wrong number of frames')
        if args.logo:
            state['sources']['logo'] = snapshot(args.logo, public / 'logo.png')
            logo = probe(public / 'logo.png')
            if not any(s.get('codec_name') == 'png' for s in logo.get('streams', [])):
                raise ValueError('Logo contents must be PNG')
        for name, target in [('template.tsx', 'index.tsx'), ('remotion.config.ts', 'remotion.config.ts')]:
            shutil.copy2(ROOT / name, run / target)
        shutil.copy2(ROOT / 'Cairo.ttf', public / 'font.ttf')
        (run / 'tsconfig.json').write_text(json.dumps({'compilerOptions': {'target': 'ES2020', 'module': 'ESNext', 'jsx': 'react-jsx', 'esModuleInterop': True, 'skipLibCheck': True}}), encoding='utf-8')
        (run / 'node_modules').symlink_to(runtime / 'node_modules', target_is_directory=True)
        props = dict(title=args.title, subtitle=args.subtitle, mode=args.mode, seconds=args.seconds, hasVideo=bool(args.video), hasLogo=bool(args.logo), hasAudio=has_audio)
        (run / 'props.json').write_text(json.dumps(props, ensure_ascii=False), encoding='utf-8')
        for key, file in [('template',run/'index.tsx'),('config',run/'remotion.config.ts'),('font',public/'font.ttf'),('props',run/'props.json')]:
            state['sources'][key]={'sha256':hashlib.sha256(file.read_bytes()).hexdigest(),'bytes':file.stat().st_size}
        cmd = [str(cli), 'render', 'index.tsx', 'StudioMotion', 'render.mp4', '--props', 'props.json', '--browser-executable', chrome, '--concurrency', '1', '--crf', '17', '--codec', 'h264', '--media-cache-size-in-bytes', '33554432']
        env = os.environ.copy()
        for key in ['LD_LIBRARY_PATH', 'LD_PRELOAD', 'TMPDIR', 'NODE_OPTIONS', 'NODE_PATH']:
            env.pop(key, None)
        state['status'] = 'rendering'
        save()
        with (run / 'render.log').open('w') as log:
            result = subprocess.run(cmd, cwd=run, stdout=log, stderr=subprocess.STDOUT, env=env, timeout=1800)
        if result.returncode:
            raise ValueError('Render exited with status ' + str(result.returncode) + '; see render.log')
        info = probe(run / 'render.mp4')
        (run / 'probe.json').write_text(json.dumps(info, indent=2), encoding='utf-8')
        validate_output(info, args.seconds, has_audio)
        state['status'] = 'validated'
        save()
        print(json.dumps(dict(ok=True, output=str(run / 'render.mp4'), manifest=str(run / 'state.json')), ensure_ascii=False))
    except Exception as exc:
        state.update(status='failed', error=str(exc))
        try:
            save()
        except OSError:
            pass  # Preserve the original failure if the disk also refuses diagnostics.
        raise ValueError(str(exc) + '; retained files: ' + str(run)) from exc


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--title', required=True)
    parser.add_argument('--subtitle', default='')
    parser.add_argument('--video', default='')
    parser.add_argument('--logo', default='')
    parser.add_argument('--seconds', type=int, default=30)
    parser.add_argument('--mode', choices=['split', 'title'], default='split')
    parser.add_argument('--output', required=True)
    try:
        render(parser.parse_args())
    except Exception as exc:
        print(str(exc), file=sys.stderr)
        sys.exit(1)
