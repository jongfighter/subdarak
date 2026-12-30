# ffmpeg 원본에서 LGPL이 아닌 글(MIT, BSD, ISC, zlib)이 적힌 주석을 파일 이름과 함께 모은다.
# ffmpeg_notices.py <원본 폴더> <결과 파일>
import re
import sys
from pathlib import Path

SOURCE = {'.c', '.h', '.cpp', '.m', '.asm', '.S', '.cl', '.cu', '.cuh', '.metal', '.comp', '.glsl'}
COMMENT = re.compile(r'(?s:/\*.*?\*/)|(?m:(?:^;.*\n)+)')
TERMS = re.compile('Permission is hereby granted|Redistribution and use|Permission to use, copy|altered source versions')

root, out = Path(sys.argv[1]), Path(sys.argv[2])
groups = {}
for folder in sorted([*root.glob('libav*'), *root.glob('libsw*'), root / 'compat', root / 'fftools']):
    for path in sorted(folder.rglob('*')):
        if path.suffix not in SOURCE or not path.is_file():
            continue
        for comment in COMMENT.findall(path.read_text(encoding='utf-8', errors='replace')):
            if TERMS.search(re.sub(r'[\s*;]+', ' ', comment)):
                groups.setdefault(comment.strip(), []).append(path.relative_to(root).as_posix())
head = 'Parts of FFmpeg that carry their own copyright and permission notices.'
body = ''.join(f"\n\n{'-' * 40}\n" + '\n'.join(paths) + '\n\n' + comment for comment, paths in groups.items())
out.write_text(head + body + '\n', encoding='utf-8')
