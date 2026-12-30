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
body = ''.join(f"\n\n{'-' * 40}\n" + '\n'.join(paths) + '\n\n' + text for text, paths in groups.items())
out.write_text(head + body + '\n', encoding='utf-8')
