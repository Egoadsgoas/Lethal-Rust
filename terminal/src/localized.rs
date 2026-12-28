//! Russian aliases map to the original command graph. English input and unknown
//! text remain untouched; localization never creates commands, currency or routes.
use std::borrow::Cow;
fn cyrillic(s:&str)->bool{s.chars().any(|c|('\u{400}'..='\u{52f}').contains(&c))}
fn moon(s:&str)->Option<&'static str>{Some(match s{
    "компания"|"гордион"|"71-гордион" => "company",
    "экспериментейшн"|"экспериментация"|"эксперимент"|"41-экспериментейшн"=>"experimentation",
    "ашуранс"|"асшуранс"|"ассюранс"|"220-ашуранс"=>"assurance",
    "воу"|"56-воу"=>"vow","оффенс"|"офенс"|"21-оффенс"=>"offense",
    "марч"|"61-марч"=>"march","адамантс"|"адаманс"|"20-адаманс"=>"adamance",
    "ренд"|"85-ренд"=>"rend","дайн"|"7-дайн"=>"dine","титан"|"8-титан"=>"titan",
    "артифис"|"68-артифис"=>"artifice","ликвидейшн"|"5-ликвидейшн"=>"liquidation",
    "эмбрион"|"44-эмбрион"=>"embrion",_=>return None})}
fn item(s:&str)->Option<&'static str>{Some(match s{
    "фонарик"|"фонарь"|"обычный фонарик"=>"flashlight",
    "про"|"про-фонарик"|"про фонарик"=>"pro-flashlight",
    "рация"=>"walkie-talkie","лопата"=>"shovel","отмычка"=>"lockpicker",
    "светошумовая граната"|"флешка"=>"stun grenade","бумбокс"=>"boombox",
    "ингалятор"|"ингалятор тзп"=>"tzp-inhalant","электрошокер"|"шокер"=>"zap gun",
    "джетпак"=>"jetpack","раздвижная лестница"=>"extension ladder",
    "радар-бустер"=>"radar-booster","баллончик с краской"|"баллончик"=>"spray paint",
    "гербицид"=>"weed killer","поясная сумка"=>"belt bag",
    "корабельный гудок"=>"loud horn","телепорт"=>"teleporter",
    "обратный телепорт"=>"inverse teleporter","транслятор сигналов"=>"signal translator",
    "грузовик"=>"cruiser",_=>return None})}
pub fn normalize(input:&str)->Cow<'_,str>{
    if !cyrillic(input){return Cow::Borrowed(input)}
    let lower=input.trim().to_lowercase();
    let tokens:Vec<&str>=lower.split_whitespace().collect();
    let Some((&first,rest))=tokens.split_first() else{return Cow::Borrowed(input)};
    let lone=match first{
        "помощь"|"инфо"=>Some("help"),"луны"=>Some("moons"),"магазин"=>Some("store"),
        "скан"|"сканировать"=>Some("scan"),"да"|"подтвердить"=>Some("confirm"),
        "нет"|"отмена"|"отменить"=>Some("deny"),"монитор"=>Some("view monitor"),"камера"|"сменить"=>Some("switch"),
        _=>None,
    };
    if rest.is_empty(){if let Some(s)=lone{return Cow::Owned(s.to_owned())}}
    if matches!(first,"route"|"курс"|"лететь"){
        let q=rest.join(" ");
        if let Some(name)=moon(&q){return Cow::Owned(format!("route {name}"))}
        if !q.is_empty() && !cyrillic(&q){return Cow::Owned(format!("route {q}"))}
    }
    if matches!(first,"buy"|"купить"){
        // Last decimal quantity is forwarded verbatim, not clamped or guessed.
        let (target,quantity)=if rest.last().is_some_and(|x|x.bytes().all(|b|b.is_ascii_digit())){(&rest[..rest.len()-1],rest.last().copied())}else{(rest,None)};
        let q=target.join(" ");
        let canonical=item(&q).or_else(||(!q.is_empty()&&!cyrillic(&q)).then_some(q.as_str()));
        if let Some(name)=canonical{
            return Cow::Owned(match quantity{Some(n)=>format!("buy {name} {n}"),None=>format!("buy {name}")})
        }
    }
    // Unknown Russian text does not turn into a purchase/confirmation.
    Cow::Borrowed(input)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn preserves_unknown_and_original_english(){
        for v in ["buy flashlight 2","route march","unknown","купить неизвестное","да сейчас"]{
            assert_eq!(normalize(v),v);
        }
        for (a,b) in [("КУПИТЬ ФОНАРИК 2","buy flashlight 2"),("buy фонарик","buy flashlight"),
            ("купить поясная сумка 1","buy belt bag 1"),("лететь Марч","route march"),("курс March","route march"),
            ("да","confirm"),("магазин","store"),("нет","deny")]{
            assert_eq!(normalize(a),b);
        }
    }
}