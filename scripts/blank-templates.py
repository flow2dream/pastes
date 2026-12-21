"""Regenerate Pastes' two blank, macro-free Office templates. No downloads."""
from pathlib import Path
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED
from xml.etree.ElementTree import fromstring

XML = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
REL = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
PKG = 'http://schemas.openxmlformats.org/package/2006/relationships'
SML = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main'
OUT = Path(__file__).resolve().parent.parent / 'assets' / 'Templates'
OUT.mkdir(exist_ok=True)


def link(kind, target):
    return (f'<Relationships xmlns="{PKG}"><Relationship Id="rId1" '
            f'Type="{REL}/{kind}" Target="{target}"/></Relationships>')


def template(ext, main, contents, types):
    overrides = ''.join(f'<Override PartName="/{name}" ContentType="application/vnd.openxmlformats-officedocument.{kind}+xml"/>'
                        for name, kind in types.items())
    manifest = ('<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
                '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
                '<Default Extension="xml" ContentType="application/xml"/>' + overrides + '</Types>')
    path = OUT / ('Blank.' + ext)
    with ZipFile(path, 'w') as out:
        for name, xml in {'[Content_Types].xml': manifest, '_rels/.rels': link('officeDocument', main), **contents}.items():
            raw = (XML + xml).encode('utf-8')
            fromstring(raw)
            out.writestr(ZipInfo(name, (2026, 1, 1, 0, 0, 0)), raw, compress_type=ZIP_DEFLATED)
    with ZipFile(path) as saved:
        assert saved.testzip() is None
        assert main in saved.namelist()


template('docx', 'word/document.xml', {'word/document.xml':
         '<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">'
         '<w:body><w:p/><w:sectPr><w:pgSz w:w="11906" w:h="16838"/>'
         '<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/>'
         '</w:sectPr></w:body></w:document>'}, {'word/document.xml': 'wordprocessingml.document.main'})
template('xlsx', 'xl/workbook.xml', {
    'xl/workbook.xml': f'<workbook xmlns="{SML}" xmlns:r="{REL}"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>',
    'xl/_rels/workbook.xml.rels': link('worksheet','worksheets/sheet1.xml'),
    'xl/worksheets/sheet1.xml': f'<worksheet xmlns="{SML}"><sheetData/></worksheet>'},
    {'xl/workbook.xml': 'spreadsheetml.sheet.main', 'xl/worksheets/sheet1.xml': 'spreadsheetml.worksheet'})
