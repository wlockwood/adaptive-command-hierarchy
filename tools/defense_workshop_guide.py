"""Render only the workshop's fixed trusted Markdown guides and tour assets.

This deliberately small renderer supports the documentation subset in this
repository. It escapes source HTML and never serves user-chosen filesystem paths.
"""
from html import escape
from pathlib import Path
import re
from urllib.parse import urlsplit

ROOT=Path(__file__).resolve().parent.parent
DOCUMENTS=ROOT/'examples/bar-defense-templates'
ASSETS=DOCUMENTS/'images/workshop-tour'
PAGES={'start':('WORKSHOP.md','Workshop guide'),
       'outpost':('OUTPOST-ASSESSMENT.md','Reading outpost results'),
       'reference':('WORKSHOP-REFERENCE.md','Setup and reference')}
LINKS={'WORKSHOP.md':'/guide','OUTPOST-ASSESSMENT.md':'/guide/outpost','WORKSHOP-REFERENCE.md':'/guide/reference'}
IMAGE_NAMES=frozenset(('01-overview.png','02-place-and-edit.png','03-test-and-replay.png','04-outpost-results.png','05-save-and-compare.png'))
TOKENS=re.compile(r'`[^`\n]+`|!\[[^\]\n]*\]\([^\s)]+\)|\[[^\]\n]+\]\([^\s)]+\)|\*\*[^*\n]+\*\*|\*[^*\n]+\*')


def _target(value,*,image=False):
    path,_,fragment=value.partition('#')
    if image:
        prefix='images/workshop-tour/'
        if path.startswith(prefix) and path[len(prefix):] in IMAGE_NAMES:
            return '/guide-assets/'+path[len(prefix):]
        return None
    if path in LINKS:return LINKS[path]+('#'+fragment if fragment else '')
    if not path and fragment:return '#'+fragment
    if value in ('http://127.0.0.1:8877','http://127.0.0.1:8877/','http://localhost:8877','http://localhost:8877/'):
        return '/'
    if value.startswith('/') and not value.startswith('//'):
        return value if path in ('/','/guide','/guide/outpost','/guide/reference') else None
    parsed=urlsplit(value)
    if parsed.scheme in ('https','http') and parsed.netloc:return value
    return None


def _inline(text):
    output=[];position=0
    for match in TOKENS.finditer(text):
        output.append(escape(text[position:match.start()]));token=match.group();position=match.end()
        if token.startswith('`'):output.append('<code>'+escape(token[1:-1])+'</code>')
        elif token.startswith('**'):output.append('<strong>'+_inline(token[2:-2])+'</strong>')
        elif token.startswith('*'):output.append('<em>'+_inline(token[1:-1])+'</em>')
        else:
            image=token.startswith('!');label,target=re.match(r'!?\[([^\]]*)\]\(([^)]+)\)',token).groups()
            destination=_target(target,image=image)
            if destination and image:output.append('<a class="image-link" href="'+escape(destination,quote=True)+'" target="_blank" rel="noopener"><img src="'+escape(destination,quote=True)+'" alt="'+escape(label,quote=True)+'" loading="lazy"></a>')
            elif destination:output.append('<a href="'+escape(destination,quote=True)+'">'+_inline(label)+'</a>')
            elif image:output.append('<span class="illustration-pending">'+escape(label)+' (illustration unavailable)</span>')
            else:output.append(escape(label)+' (<code>'+escape(target)+'</code>)')
    output.append(escape(text[position:]));return ''.join(output)


def render_markdown(text):
    lines=text.splitlines();output=[];toc=[];slugs={};paragraph=[];listing=None;index=0
    def flush():
        if paragraph:output.append('<p>'+_inline(' '.join(paragraph))+'</p>');paragraph.clear()
    def close_list():
        nonlocal listing
        if listing:output.append('</'+listing+'>');listing=None
    while index<len(lines):
        line=lines[index];stripped=line.strip()
        if not stripped:flush();close_list();index+=1;continue
        if stripped.startswith('```'):
            flush();close_list();index+=1;code=[]
            while index<len(lines) and not lines[index].strip().startswith('```'):
                code.append(lines[index]);index+=1
            output.append('<pre><code>'+escape('\n'.join(code))+'</code></pre>');index+=1;continue
        heading=re.match(r'^(#{1,4})\s+(.+)$',line)
        if heading:
            flush();close_list();level=len(heading[1]);label=heading[2]
            slug=re.sub(r'[^a-z0-9]+','-',re.sub(r'[`*]','',label).lower()).strip('-') or 'section'
            slugs[slug]=slugs.get(slug,0)+1;identifier=slug+('-'+str(slugs[slug]) if slugs[slug]>1 else '')
            output.append(f'<h{level} id="{identifier}">'+_inline(label)+f'</h{level}>')
            if level==2:toc.append((identifier,re.sub(r'[`*]','',label)))
            index+=1;continue
        if line.startswith('|') and index+1<len(lines) and re.fullmatch(r'[\s|:\-]+',lines[index+1]) and '-' in lines[index+1]:
            flush();close_list();cells=lambda value:[c.strip() for c in value.strip().strip('|').split('|')]
            output.append('<div class="table-wrap"><table><thead><tr>'+''.join('<th>'+_inline(c)+'</th>' for c in cells(line))+'</tr></thead><tbody>');index+=2
            while index<len(lines) and lines[index].startswith('|'):
                output.append('<tr>'+''.join('<td>'+_inline(c)+'</td>' for c in cells(lines[index]))+'</tr>');index+=1
            output.append('</tbody></table></div>');continue
        item=re.match(r'^\s*(?:(\d+)\.|([-*]))\s+(.+)$',line)
        if item:
            flush();kind='ol' if item[1] else 'ul'
            if listing!=kind:close_list();listing=kind;output.append('<'+kind+'>')
            output.append('<li>'+_inline(item[3])+'</li>');index+=1;continue
        close_list()
        if re.fullmatch(r'!\[[^\]]*\]\([^\s)]+\)',stripped):
            flush();output.append('<figure>'+_inline(stripped)+'</figure>');index+=1;continue
        paragraph.append(stripped);index+=1
    flush();close_list();return '\n'.join(output),toc


def guide_page(page='start'):
    if page not in PAGES:raise KeyError('Unknown guide page')
    filename,title=PAGES[page]
    content,toc=render_markdown((DOCUMENTS/filename).read_text(encoding='utf-8'))
    navigation=''.join('<li><a href="#'+escape(identifier)+'">'+escape(label)+'</a></li>' for identifier,label in toc)
    tabs=''.join('<a '+('aria-current="page" ' if key==page else '')+'href="'+LINKS[name]+'">'+escape(label)+'</a>' for key,(name,label) in PAGES.items())
    html='''<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>'''+escape(title)+''' · ACH</title><link rel="stylesheet" href="/guide.css"></head><body><a class="skip-link" href="#guide-content">Skip to guide</a><header><a class="brand" href="/">ACH <strong>Defense Workshop</strong></a><a class="back" href="/">Back to workshop</a></header><div class="guide-shell"><nav class="guide-nav" aria-label="Guide pages">'''+tabs+'''<p>On this page</p><ul>'''+navigation+'''</ul><small>Open any tour image to inspect it at full size.</small></nav><main id="guide-content" tabindex="-1">'''+content+'''<footer>Local workshop guide · Screenshots show recorded demonstration layouts, not recommended defenses.</footer></main></div></body></html>'''
    return html.encode('utf-8')


def guide_asset(filename):
    if filename not in IMAGE_NAMES:raise KeyError('Unknown guide image')
    return (ASSETS/filename).read_bytes()
