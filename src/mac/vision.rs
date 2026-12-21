//! Keep the Vision request, observation objects and source image on their
//! worker. Only strings and normalized coordinates are sent back to AppKit.
use super::*;
use objc2::{rc::Allocated, runtime::AnyClass};
use pastes::recognition::{Line, Page};
use std::ptr::null_mut;

use objc2_core_foundation::CFRetained;
use objc2_core_graphics::CGImage;

pub enum Input {
    Encoded(Vec<u8>),
    Pixels(CFRetained<CGImage>),
}

pub fn recognize(input: Input, letters: bool) -> Result<Page> {
    let bundle = NSBundle::bundleWithPath(&ns("/System/Library/Frameworks/Vision.framework"))
        .ok_or("Missing Vision")?;
    // SAFETY: the only bundle loaded here is Apple's Vision framework.
    unsafe { bundle.loadAndReturnError() }.map_err(|e| e.localizedDescription().to_string())?;
    let req = AnyClass::get(c"VNRecognizeTextRequest").ok_or("Missing recognition request")?;
    let handler = AnyClass::get(c"VNImageRequestHandler").ok_or("Missing image handler")?;
    let mut lines = Vec::new();
    // SAFETY: selectors and LP64 parameter types follow Vision's Objective-C
    // headers. All observations are retained only inside this autorelease pool.
    unsafe {
        let request: R<AnyObject> = msg_send![req, new];
        let _: () = msg_send![&*request,setRecognitionLevel:0isize];
        let langs = NSArray::from_retained_slice(&[ns("zh-Hans"), ns("en-US")]);
        let _: () = msg_send![&*request,setRecognitionLanguages:&*langs];
        let _: () = msg_send![&*request,setUsesLanguageCorrection:false];
        let alloc: Allocated<AnyObject> = msg_send![handler, alloc];
        let options = NSDictionary::<NSString, AnyObject>::new();
        let handler: R<AnyObject> = match input {
            Input::Encoded(bytes) => {
                let data = NSData::with_bytes(&bytes);
                msg_send![alloc,initWithData:&*data,options:&*options]
            }
            Input::Pixels(cg) => msg_send![alloc,initWithCGImage:&*cg,options:&*options],
        };
        let requests = NSArray::from_retained_slice(std::slice::from_ref(&request));
        let mut err: *mut NSError = null_mut();
        let ok: bool =
            msg_send![&*handler,performRequests:&*requests,error:&mut err as *mut *mut NSError];
        if !ok {
            return Err(err
                .as_ref()
                .map_or_else(
                    || "Vision unavailable".to_string(),
                    |e| e.localizedDescription().to_string(),
                )
                .into());
        }
        let obs: Option<R<NSArray<AnyObject>>> = msg_send![&*request, results];
        let mut budget = 3600usize;
        if let Some(obs) = obs {
            for region in obs.iter().take(3000) {
                let candidates: R<NSArray<AnyObject>> = msg_send![&*region,topCandidates:1usize];
                let Some(best) = candidates.firstObject() else {
                    continue;
                };
                let s: R<NSString> = msg_send![&*best, string];
                let text = s.to_string();
                let bounds: NSRect = msg_send![&*region, boundingBox];
                let area = rr(bounds).clip(rect(0., 0., 1., 1.));
                let mut letters_in = Vec::new();
                if letters && text.chars().count() <= budget {
                    let mut utf16 = 0;
                    for (i, ch) in text.char_indices() {
                        budget -= 1;
                        let range = NSRange::new(utf16, ch.len_utf16());
                        utf16 += range.length;
                        let ob: Option<R<AnyObject>> = msg_send![&*best,boundingBoxForRange:range,error:null_mut::<*mut NSError>()];
                        if let Some(ob) = ob {
                            let b: NSRect = msg_send![&*ob, boundingBox];
                            let b = rr(b);
                            if b.w > 0. && b.h > 0. {
                                letters_in.push((i, b))
                            }
                        }
                    }
                    // Some languages give a single box for the whole word.
                    // Partition repeated boxes to permit partial text selection.
                    let mut i = 0;
                    while i < letters_in.len() {
                        let mut j = i + 1;
                        let b = letters_in[i].1;
                        while j < letters_in.len() && letters_in[j].1 == b {
                            j += 1
                        }
                        if j > i + 1 {
                            let w = b.w / (j - i) as f64;
                            for (offset, a) in letters_in[i..j].iter_mut().enumerate() {
                                a.1 = rect(b.x + w * offset as f64, b.y, w, b.h)
                            }
                        }
                        i = j;
                    }
                }
                lines.push(Line {
                    text,
                    rect: area,
                    letters: letters_in,
                });
            }
        }
    }
    Ok(Page::new(lines))
}
