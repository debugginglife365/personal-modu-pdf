//! 쪽 그림을 슬라이드 한 장에 하나씩 넣은 pptx를 직접 만든다(Linux판: PowerPoint 없이 Windows판과 같은 결과).
use crate::error::{Error, Result};
use std::io::Write;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const CT: &str = "application/vnd.openxmlformats-officedocument";
const TREE: &str = r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#;

fn xml(body: String) -> String {
    format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>{body}"#)
}

fn rels(list: &[(&str, String)]) -> String {
    let inner: String = list.iter().enumerate().map(|(i, (kind, target))| format!(r#"<Relationship Id="rId{}" Type="{REL}/{kind}" Target="{target}"/>"#, i + 1)).collect();
    xml(format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{inner}</Relationships>"#))
}

fn theme() -> String {
    let color = |n: &str, v: &str| format!(r#"<a:{n}><a:srgbClr val="{v}"/></a:{n}>"#);
    let colors: String = [("dk1", "000000"), ("lt1", "FFFFFF"), ("dk2", "1F2937"), ("lt2", "EEEEEE"), ("accent1", "4472C4"), ("accent2", "ED7D31"), ("accent3", "A5A5A5"), ("accent4", "FFC000"), ("accent5", "5B9BD5"), ("accent6", "70AD47"), ("hlink", "0563C1"), ("folHlink", "954F72")]
        .iter()
        .map(|(n, v)| color(n, v))
        .collect();
    let font = r#"<a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/>"#;
    let fill = r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#.repeat(3);
    let line = format!(r#"<a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>"#).repeat(3);
    let effect = "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3);
    xml(format!(
        r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="ModuPDF"><a:themeElements><a:clrScheme name="c">{colors}</a:clrScheme><a:fontScheme name="f"><a:majorFont>{font}</a:majorFont><a:minorFont>{font}</a:minorFont></a:fontScheme><a:fmtScheme name="s"><a:fillStyleLst>{fill}</a:fillStyleLst><a:lnStyleLst>{line}</a:lnStyleLst><a:effectStyleLst>{effect}</a:effectStyleLst><a:bgFillStyleLst>{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#
    ))
}

/// `slide`, `sizes`는 pt 단위. 크기가 다른 쪽은 비율을 지켜 가운데에 둔다.
pub fn images_to_pptx(images: &[PathBuf], slide: (f32, f32), sizes: &[(f32, f32)], output: &Path) -> Result<()> {
    // PowerPoint의 쪽 크기 한계(72~4032pt)
    let k = (4032.0 / slide.0.max(slide.1)).min(1.0).max(72.0 / slide.0.min(slide.1));
    let emu = |pt: f32| (pt * 12700.0).round() as i64;
    let (sw, sh) = (slide.0 * k, slide.1 * k);
    let zerr = |e: zip::result::ZipError| Error::internal(format!("pptx를 만들지 못했습니다: {e}"));
    let part = output.with_extension("pptx-part");
    let mut z = zip::ZipWriter::new(std::fs::File::create(&part)?);
    let opt = SimpleFileOptions::default();
    let mut put = |name: &str, body: &[u8]| -> Result<()> {
        z.start_file(name, opt).map_err(zerr)?;
        z.write_all(body)?;
        Ok(())
    };

    let n = images.len();
    let slides_ct: String = (1..=n).map(|i| format!(r#"<Override PartName="/ppt/slides/slide{i}.xml" ContentType="{CT}.presentationml.slide+xml"/>"#)).collect();
    put("[Content_Types].xml", xml(format!(
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/ppt/presentation.xml" ContentType="{CT}.presentationml.presentation.main+xml"/><Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="{CT}.presentationml.slideMaster+xml"/><Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="{CT}.presentationml.slideLayout+xml"/><Override PartName="/ppt/theme/theme1.xml" ContentType="{CT}.theme+xml"/>{slides_ct}</Types>"#
    )).as_bytes())?;
    put("_rels/.rels", rels(&[("officeDocument", "ppt/presentation.xml".into())]).as_bytes())?;

    let ids: String = (0..n).map(|i| format!(r#"<p:sldId id="{}" r:id="rId{}"/>"#, 256 + i, i + 3)).collect();
    put("ppt/presentation.xml", xml(format!(
        r#"<p:presentation {NS}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx="{}" cy="{}"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#,
        emu(sw), emu(sh)
    )).as_bytes())?;
    let mut list = vec![("slideMaster", "slideMasters/slideMaster1.xml".to_string()), ("theme", "theme/theme1.xml".to_string())];
    list.extend((1..=n).map(|i| ("slide", format!("slides/slide{i}.xml"))));
    put("ppt/_rels/presentation.xml.rels", rels(&list).as_bytes())?;

    put("ppt/theme/theme1.xml", theme().as_bytes())?;
    put("ppt/slideMasters/slideMaster1.xml", xml(format!(
        r#"<p:sldMaster {NS}><p:cSld><p:spTree>{TREE}</p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>"#
    )).as_bytes())?;
    put("ppt/slideMasters/_rels/slideMaster1.xml.rels", rels(&[("slideLayout", "../slideLayouts/slideLayout1.xml".into()), ("theme", "../theme/theme1.xml".into())]).as_bytes())?;
    put("ppt/slideLayouts/slideLayout1.xml", xml(format!(r#"<p:sldLayout {NS} type="blank"><p:cSld name="Blank"><p:spTree>{TREE}</p:spTree></p:cSld></p:sldLayout>"#)).as_bytes())?;
    put("ppt/slideLayouts/_rels/slideLayout1.xml.rels", rels(&[("slideMaster", "../slideMasters/slideMaster1.xml".into())]).as_bytes())?;

    for (i, (img, (w, h))) in images.iter().zip(sizes).enumerate() {
        let i = i + 1;
        let s = (sw / w).min(sh / h);
        let (w, h) = (w * s, h * s);
        put(&format!("ppt/slides/slide{i}.xml"), xml(format!(
            r#"<p:sld {NS}><p:cSld><p:spTree>{TREE}<p:pic><p:nvPicPr><p:cNvPr id="2" name="page{i}"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic></p:spTree></p:cSld></p:sld>"#,
            emu((sw - w) / 2.0), emu((sh - h) / 2.0), emu(w), emu(h)
        )).as_bytes())?;
        put(&format!("ppt/slides/_rels/slide{i}.xml.rels"), rels(&[("slideLayout", "../slideLayouts/slideLayout1.xml".into()), ("image", format!("../media/image{i}.png"))]).as_bytes())?;
        put(&format!("ppt/media/image{i}.png"), &std::fs::read(img)?)?;
    }
    z.finish().map_err(zerr)?;
    std::fs::rename(&part, output)?;
    Ok(())
}
