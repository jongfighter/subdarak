# llama.cpp 웹 화면 소스와 그 꾸러미의 라이선스 글을 모은다. 같은 글은 묶는다.
# ui_notices.py <ui 폴더> <결과 파일>
import re
import sys
from pathlib import Path

NAME = re.compile(r'(?i)licen[sc]e|copying|copyright|unlicense|notice|^ofl|brand-usage')
CODE = {'.js', '.mjs', '.cjs', '.ts', '.json', '.svelte', '.css', '.map'}

root, out = Path(sys.argv[1]), Path(sys.argv[2])
groups = {}
for path in sorted(root.rglob('*')):
    if NAME.search(path.name) and path.suffix not in CODE and path.is_file():
        text = path.read_text(encoding='utf-8', errors='replace').strip()
        groups.setdefault(text, []).append(path.relative_to(root).as_posix())
head = "Licences of the packages of the llama.cpp web interface, which is built into llama.cpp's server library."
# 글꼴의 저작권 표시는 압축된 글꼴 안에만 있다. OFL 의 글은 꾸러미의 Geist 글꼴에 딸려 온다.
head += """

Fonts built into the same library, all under the SIL Open Font License 1.1 (its text is below, with the Geist fonts):
- KaTeX fonts: Copyright (c) 2009-2010, Design Science, Inc. (<www.mathjax.org>). Copyright (c) 2014-2018 Khan Academy (<www.khanacademy.org>), with Reserved Font Names KaTeX_AMS, KaTeX_Caligraphic, KaTeX_Fraktur, KaTeX_Main, KaTeX_Math, KaTeX_SansSerif, KaTeX_Script, KaTeX_Size1, KaTeX_Size2, KaTeX_Size3, KaTeX_Size4, KaTeX_Typewriter.
- Llama Sans, Llama Mono: Copyright 2024 The Geist Project Authors (https://github.com/vercel/geist-font). Modifications copyright 2026 the Llama Sans authors and the Llama Mono authors."""
body = ''.join(f"\n\n{'-' * 40}\n" + '\n'.join(paths) + '\n\n' + text for text, paths in groups.items())
out.write_text(head + body + '\n', encoding='utf-8')
