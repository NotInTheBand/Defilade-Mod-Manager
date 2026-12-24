extends RefCounted
# dmm-lobby-mods-not-for-release
#
# Asks players without the manager in the lobby's chat whether they consent to the mods, reads their answers
# and confirms them. It knows neither the game nor Steam: `asking.gd` passes people, questions and lines in, sends
# what `say` hands out, and calls `tick`. It runs on one PC of the lobby only, so the question comes once.
#
# A no always counts. A yes counts only if it is surely meant for the question, because "ok" and "yes" are
# also what people say to each other. Silence is never a yes. Answers belong to a player's Steam number,
# which Steam puts on every line, never to a name.

signal say(text: String)                           # one line for the lobby's chat, at most LONGEST letters
signal answered(id: int, said: String, code: String)      # "yes" or "no", and the question that was answered
signal asked(ids: Array, code: String)            # they have the whole question in front of them now

const TAG := "[Mods]"
const LONGEST := 120                # the game cuts what is longer
const LINE_GAP := 1.2               # seconds between two of our lines
const ECHO := 8.0                   # Steam sends our own lines back. Without that, nobody has read them
const SETTLE := 3.0                 # after the question changed. consent.gd has waited 6 seconds before that for a manager to show
const SETTLE_AGAIN := 8.0           # for people who were asked before: whoever turned one mod on may turn on another
const SETTLE_PEOPLE := 2.0
const SETTLE_MOST := 30.0
const ROUND_GAP := 30.0
const MOST_ROUNDS := 5              # questions to one player within ROUNDS_IN seconds, however often they come back
const ROUNDS_IN := 600.0
const PATIENT := 120.0              # after that many questions: only those who stay, and only so often
const MOST_PAST := 50
const REMIND := 60.0
const REMIND_SOONEST := 20.0        # the lobby's page shows the last 8 lines. Once ours have gone, it's said earlier
const OUT_OF_SIGHT := 6
const TOO_SOON := 1.0               # nobody reads that fast, so it was meant for an older question
const EARLY := 60.0                 # so long an answer waits for the question that it came before
const CONFIRM_GAP := 5.0
const ASKS_AGAIN := 15.0            # a second "y" so long after we confirmed the first asks whether it counts
const FLIPS := 4                     # whoever changes their mind that often hears of it only now and then
const FLIPS_GAP := 20.0
const CONFIRMS_GAP := 3.0           # several who answer at once get one line
const HINT_GAP := 12.0
const JUST_ASKED := 40.0
const THEIR_QUESTION := 30.0         # so long a "y" may be meant for what another player has asked
const HINT_AFTER := 1.5             # somebody who writes in two lines gets to finish
const HINT_LATER := 6.0             # the question has only just come, which mostly is enough
const MOST_HINTS := 3
const HELP_GAP := 20.0
const MOST_HELPS := 2
const MOST_FEWER := 3               # how often somebody who said no hears that a mod is gone
const MOST_LIST_LINES := 4
const NEWS_GAP := 15.0
const NEWS_AFTER := 3.0
const NAME_LONGEST := 16
const MOD_LONGEST := 24
## In place of the usual line, for a part of a mod that lets its host do more than the name tells.
const TELLS := {
	"scenario_box/gods_eye": [" With Gods Eye View the host sees the whole map and can add, move and remove units on every side.",
		" The host can also give them orders and call in fire."],
}

## Whether an answer to an older question still counts for the one there is now, for example because
## somebody has only left. `consent.gd` knows that.
var still := func(code: String) -> bool: return code == _code

# Repeated letters are taken out of both sides before comparing, so "yesss" is "yes". Only words that surely
# say yes belong here: what also means "good" or "whatever" goes into PERHAPS.
const YES := "soglasen,soglasna,haan,ใช่,y,yes,yeah,yea,yh,yep,yup,yess,yas,ye,yeh,yah,ya,aye,ok,okay,okey,k,sure,fine,agree,agreed,accept,accepted,consent,allow,absolutely,definitely,affirmative,👍,✅,✔," \
	+ "ja,jo,jap,jep,jup,einverstanden,oui,ouais,daccord,jaccepte,accepte,si,sí,vale,acepto,sim,aceito,concordo,sì,accetto,daccordo,tak,zgoda,zgadzam,da,да,ага,ок,окей,согласен,согласна,так,згоден,згодна," \
	+ "ano,áno,souhlasím,evet,tamam,igen,kyllä,joo,akkoord,okej,iya,setuju,ναι,نعم,موافق,כן,हाँ," \
	+ "是,是的,好,好的,好的谢谢,好谢谢,可以,可以的,同意,我同意,はい,うん,同意します,네,넵,예,응,ㅇ,ㅇㅋ,동의,동의합니다,동의해요"
const NO := "nyet,nahi,không,ไม่,ไม่เอา,ไม่ครับ,ไม่ค่ะ,nggak,enggak,ayaw,iie,нельзя,nemoj,buyao,n,no,nty,nope,nop,noe,nah,na,nay,never,disagree,decline,declined,refuse,refused,deny,reject,negative,vanilla,without,👎,❌,✖," \
	+ "nein,nö,kein,keine,ohne,non,sans,não,nao,sem,sin,senza,nie,bez,nee,geen,нет,неа,не,против,без,ні,ne,hayır,hayir,nem,ei,nej,nei,tidak,gak,όχι,οχι,لا,לא,नहीं," \
	+ "不,不是,不要,不行,不可以,不用,不想,不要了,不用了,不了,不用了谢谢,不用谢谢,不要mod,不要模组,結構です,不同意,我不同意,拒绝,我拒绝,いいえ,いや,だめ,ダメ,嫌,嫌だ,同意しません,아니,아니요,아니오,ㄴ,싫어,싫어요,안돼,안돼요"
const NOT := "not,dont,cant,wont,cannot,doesnt,wouldnt,didnt,nicht,pas"
const NO_AS_NOT := ["не", "ні", "nie", "não", "nao", "non", "ne"]
const FILLER := "please,pls,plz,thanks,thank,you,thx,ty,man,bro,mate,dude,sir,guys,to,the,mod,mods,modded,with,me,by,i,im,am,do,it,its,is,thats,that,for,of" \
	+ ",would,id,ill,like,love,want,really,rather,these,those,this,them,all,any,use,have,give,my,can,may,are,very,much,się,sie,danke,bitte,merci,gracias,obrigado,grazie,dzięki,спасибо" \
	+ ",a,an,lol,haha,hell,fuck,fucking,damn,boss,will,just,ich,will,möchte,yo,quiero,je,veux,eu,quero,chcę,chce,хочу,надо,я"
# Yes in one language and something else in another: "thanks", "so", "again", "year". They count from somebody
# known to write in that language, or once we have asked back. The language, or "" if we have no text in it.
const TWO_WAYS := {"tak": "pl", "так": "uk", "igen": "", "ano": "", "jo": "de"}
# "Please" and "thank you" beside a yes or a no.
const POLITE := "tak,tack,graag,bedankt,dank,dankjewel,děkuji,díky,dekuji,prosím,prosim,proszę,prosze,poproszę,dziękuję,dziekuje,teşekkürler,tesekkurler,teşekkür,ederim,lütfen,lutfen,köszönöm,kérem,kiitos," \
	+ "пожалуйста,пж,дякую,будь,ласка,por,favor,お願いします,谢谢,ありがとう,감사합니다,부탁해요,terima,kasih"
# Whoever says that needs it in other words, and says which language would help.
const LOST := {"cant type": "", "i cant type": "", "where do i get it": "", "where do i get them": "", "where do i download": "", "link?": "", "link": "", "i dont understand": "", "dont understand": "", "i dont get it": "", "i dont speak english": "", "no english": "", "dont speak english": "", "sorry no english": "", "my english is bad": "",
	"no entiendo": "es", "no comprendo": "es", "no hablo ingles": "es", "no hablo inglés": "es", "español": "es", "não entendi": "pt", "nao entendi": "pt", "não entendo": "pt", "nao entendo": "pt", "não falo inglês": "pt", "nao falo ingles": "pt",
	"non capisco": "it", "non ho capito": "it", "je comprends pas": "fr", "je ne comprends pas": "fr", "jcomprends pas": "fr", "jai pas compris": "fr", "ich verstehe nicht": "de", "verstehe nicht": "de", "verstehe ich nicht": "de", "ich verstehe das nicht": "de",
	"nie rozumiem": "pl", "anlamadım": "tr", "anlamadim": "tr", "anlamıyorum": "tr", "не понимаю": "ru", "не понял": "ru", "я не понимаю": "ru", "не розумію": "uk", "听不懂": "zh", "看不懂": "zh", "不懂": "zh",
	"わかりません": "ja", "分かりません": "ja", "わからない": "ja", "英語わからない": "ja", "몰라요": "ko", "모르겠어요": "ko", "무슨 말이에요": "ko"}
# Beside a yes these only say it again.
const APPROVES := "good,cool,alright,great,klar,gerne,claro,dale,certo,beleza,jasne,dobrze,хорошо,конечно,course,좋아요"
# These say no only together with the mods: "mods off", "i hate mods".
const AGAINST := ["off", "hate", "suck", "sucks", "dislike", "against"]
# With repeated letters taken out. "i dont have mods" is no answer. They have to hear that nobody needs to.
const HAVING := ["have", "got", "use", "ned", "instal", "instaled", "download"]
# Beside a no they change nothing. Beside a yes they could.
const SOFT := "sorry,actually,wait,well,then,now,still,hm,um,uh,turn,play,playing,today"
# These say that the question is meant, whatever else is being talked about.
const SURE := "y,agree,agreed,accept,accepted,consent,mod,mods,modded,同意,我同意,同意します,동의,동의합니다"
const ABOUT := "mod,mods,modded,modding,моды,мод,модов,mody,模组,モッド,모드"
# In front of a yes they make it a question, also without a question mark: "is it ok", "do i agree".
const ASKING := ["is", "do", "am", "are", "can", "may", "should", "would", "does"]
# Around a no, these only say it again: "changed my mind, no", "oops meant n", "we dont want mods".
const STILL_NO := "meant,mean,changed,mind,oops,ops,nvm,nevermind,said,already,from,hard,big,vote,votes,answer,gonna,going,say,go,going,chance,firm,solid,still"
const NO_LINES := ["heck no", "lmao no", "no maam", "nossir", "no sir", "hell naw", "doch nicht", "lieber nicht", "doch nein", "nee doch nicht", "eher nicht", "besser nicht", "ohne mods lieber", "lieber ohne mods", "ohne mods bitte", "ohne mods", "lieber ohne", "mejor no", "mejor sin mods", "sin mods mejor", "sin mods", "finalement non", "plutôt non", "sans mods", "sans mods svp", "лучше не надо", "лучше не", "лучше без", "лучше без модов", "только без модов", "melhor não", "melhor nao", "melhor sem", "melhor sem mods", "raczej nie", "lepiej nie", "bez modów", "bez modow", "bez modów proszę", "meglio di no", "meglio senza", "senza mod", "niente mod", "modsuz olsun", "modsuz", "mod istemiyorum", "やっぱりなし", "やめとく", "やめておく", "やめておきます", "モッドなしで", "モッドなし", "还是不要", "还是不要了", "还是算了", "算了", "算了吧", "안할래요", "안할래", "그냥 안할래", "모드 없이", 
	"revoke", "i revoke", "opt out", "i opt out", "withdraw", "i withdraw", "count me out", "i take back my yes", "take back my yes", "i take my yes back", "cancel my yes", "undo my yes", "get rid of them", "none", "none of them", "none pls", "none please", "none thanks", "neither", "neither of them", "không đồng ý", "bu yao", "nu vreau", "nu multumesc", "nu mulțumesc", "gak mau", "ga mau", "nggak mau", "tidak mau", "ei käy", "ne zelim", "ne želim", "ne nado", "ne hochu", "ne xochu", "net spasibo", "όχι ευχαριστώ", "nei det vil jeg ikke", "det vil jag inte", "nahi yaar", "nahi bhai", "not a chance", "certainly not", "count me out", "none of them", "hard pass", "no way jose", "in your dreams", "over my dead body", "no way", "no way man", "no way bro", "no consent", "vanilla only", "only vanilla", "i prefer vanilla", "id prefer vanilla", "prefer vanilla", "lets play vanilla", "play vanilla", "normal game", "normal game pls", "normal game please", "lets play normal", "play normal"]
# What to do with them, said about all of the mods: "turn them off", "disable the mods".
const TURN_OFF := ["disable", "remove", "uninstal"]
const TURN_ON := ["enable", "activate"]
const THEM := ["them", "these", "those", "al"]
const HANDLING := ["turn", "leave", "kep", "put", "switch", "the", "please", "pls", "plz", "just", "can", "you", "we", "all", "al", "mod", "mods", "lets"]
# Asked by people who are careful about strangers' mods. Only if nobody else is talking.
const WORRIES := ["virus", "vírus", "wirus", "вирус", "gefährlich", "banned", "peligroso", "seguro", "seguros", "читы", "бан", "ban", "baned", "vac", "cheat", "cheats", "cheating", "hack", "hacks", "hacking", "malware", "advantage", "crash", "lag", "cost", "fre", "legit", "dangerous"]
const WORRIED := ["ist", "sind", "es", "est", "é", "jest", "это", "is", "are", "wil", "can", "do", "does", "could", "would", "get"]
const WHAT_LINES := ["do i have to", "do i have to answer", "do we have to", "do i need to", "must i", "is it optional", "is that optional", "can i still play", "can i still play if i say no", "can i play without", "so i dont need them", "so i dont need to install", "do i need them", "so nothing gets installed", "does it install anything", "are they visual only", "is it visual only", "is it cosmetic", "are they cosmetic", "is it only visual", "does the host need it only", "only the host needs it", "is this official", "is this from the game", "is this steam", "wtf is this", "wth is this", "wtf", "wth", 
	"what does it do", "who said no", "who said n", "who voted no", "why is it off", "why are they off", "what do they do", "what does this do", "what do these do", "which ones", "which one", "what ones", "list", "show me", "how does this work", "how does it work", "tell me more", "more info", "consent to what", "agree to what", "yes to what", "to what"]
# Whoever is tired of us. Then nobody reminds them, and nothing counts as an answer.
const ENOUGH := ["stop", "stop it", "stop spamming", "stop spam", "stop asking", "shut up", "shut up bot", "stfu", "leave me alone", "fk off", "fuck off", "piss off", "go away", "bot stop", "enough", "stop the bot", "stop bot", "stop this bot", "mute", "mute bot", "can you stop", "please stop", "pls stop"]
# Whoever has answered and wants to know whether it arrived: they hear it once more.
const DID_IT := ["did that count", "did it count", "did it work", "did that work", "i already said yes", "i already said y", "i said yes already", "i said yes", "i said y", "already said yes", "already said y", "already did", "i already did", "i did", "already voted", "i already voted", "i voted", "already answered", "i already answered", "i answered", "i typed y", "typed y", "am i in", "did you get that", "ive already said yes", "hello i said yes", "i already typed y"]
# And whoever wants to change it: that same line says how.
const CHANGE := ["zurücknehmen", "abbrechen", "falsch geklickt", "verklickt", "vertippt", "kann ich das ändern", "kann ich das noch ändern", "cancelar", "me equivoqué", "me equivoque", "cambié de idea", "puedo cambiarlo", "annuler", "je me suis trompé", "jme suis trompé", "jai changé davis", "je peux changer", "отмена", "отменить", "ошибся", "ошиблась", "передумал", "передумала", "я передумал", "я передумала", "mudei de ideia", "errei", "posso mudar", "anuluj", "pomyłka", "pomylka", "zmieniłem zdanie", "zmieniłam zdanie", "annulla", "ho sbagliato", "ho cambiato idea", "posso cambiare", "iptal", "yanlış bastım", "yanlis bastim", "fikrimi değiştirdim", "キャンセル", "間違えた", "間違えました", "気が変わった", "取消", "按错了", "打错了", "改主意了", "취소", "잘못 눌렀어", "잘못 눌렀어요", "마음이 바뀌었어", 
	"take it back", "i take it back", "take that back", "i take that back", "undo", "undo that", "cancel", "cancel that", "wrong button", "sorry wrong button", "misclick", "missclick", "misclicked", "wrong key", "typo", "oops wrong", "change my vote", "change my answer", "change my mind", "i want to change my answer", "i want to change my vote", "i want to change my mind", "can i change my mind", "can i change my answer", "can i change my vote", "can i change it", "can i change it later", "can i change it back", "can i change that", "how do i change it", "how do i change my answer", "how do i change my vote", "how do i change my mind", "how to change", "how do i undo", "how do i undo that", "how do i take it back", "how do i cancel", "that was my brother", "that wasnt me", "didnt mean to", "didnt mean that", "i didnt mean to", "i didnt mean that", "changed my mind", "i changed my mind", "ive changed my mind"]
# There is one question for all of the mods.
const SOME := ["both", "the first", "the first one", "first one", "only the first", "just the first", "the second", "the second one", "second one", "only the second", "just the second", "only the first one", "only the second one", "the last one", "just one", "only one", "some", "some of them", "not all", "not all of them"]
# No answer yet, or a polite no.
const LATER := ["später", "spaeter", "vielleicht später", "nächstes mal", "naechstes mal", "más tarde", "mas tarde", "luego", "después", "despues", "la próxima", "la proxima", "plus tard", "la prochaine fois", "peut être plus tard", "позже", "потом", "в следующий раз", "depois", "mais tarde", "na próxima", "później", "pozniej", "następnym razem", "dopo", "più tardi", "piu tardi", "la prossima volta", "sonra", "daha sonra", "あとで", "後で", "また今度", "等下", "等一下", "以后", "以後", "下次", "나중에", "다음에", 
	"later", "maybe later", "not yet", "after this match", "after this one", "next match", "next game", "next time", "maybe next time", "not this match", "not this time", "not this game", "not today", "not tonight", "if everyone else does", "if everyone does", "if everyone agrees", "if the others do", "same as everyone"]
# With these a yes may be about something else: "yes thats me", "you sure", "y do you do that". Not if the line names the
# mods or says "agree", and not in "im fine with it".
const ELSEWHERE := ["you", "my", "give", "have", "are", "is", "am", "that", "thats", "this", "these", "those", "them", "it", "its", "any", "of", "can", "may", "use"]
const NEITHER := ["not sure", "no sure", "no idea"]
# Mostly a yes, a slip of the finger, or a key of another keyboard. Never an answer, but worth asking back.
const PERHAPS := "maybe,yes1,good,cool,alright,aight,bet,gladly,deal,roger,np,idc,idm,whatever,yse,ys,yed,yers,yesh,yeas,yex,yws,yrs,ues,tes,eys,mo,bo,ni,nk,on," \
	+ "👌,🆗,klar,gerne,claro,dale,bueno,certo,beleza,blz,dobra,dobrze,jasne,spoko,хорошо,ладно,конечно,давай,olur,nu,行,没问题,没关系,可以啊,可以吧,行吧,了解,はいはい,大丈夫,いいよ,いいです,좋아,좋아요"
const PERHAPS_LINES := ["accept it", "accept it guys", "accept guys", "accept it all", "accept this guys", "agree guys", "agree to it guys", "off", "disable", "enable", "true", "false", "100%", "-1", "50 50", "50/50", 
	"looks good", "looks good to me", "looks fun", "sounds fun", "sounds great", "sounds nice", "lgtm", "yis", "yiss", "yuh", "yessir", "yesh", "affirm", "copy", "copy that", "ten four", "im game", "bring it on", "hit me", "sounds bad", "looks bad", "sus", "kinda sus", "sounds sus", "naur", "negatory", "do one vanilla first", "lets do one round vanilla first", "lets play vanilla first", 
	"ny", "yn", "yesnt", "noyes", "yesno", "only this match", "just this match", "this match only", "just this once", "only this once", "only once", "once", "opt in", "keep them", "keep them on", "leave it on", "leave them on", "you decide", "your call", "nothing against it", "i want agree", "want agree", "đồng ý", "dong y", "được", "ได้", "ได้ครับ", "ได้ค่ะ", "ตกลง", "hao", "hao de", "keyi", "xing", "bu", "hai", "hai hai", "daijoubu", "thik hai", "theek hai", "haan bhai", "na3am", "aywa", "la", "boleh", "opo", "oo", "sige",
	"net", "davai", "da davai", "nado", "mne vse ravno", "pofig", "пофиг", "мне пофиг", "мне всё равно", "мне все равно", "норм", "можно", "я за", "давайте", "sigur", "de acord", "može", "moze", "slažem se", "slazem se", "nai", "naí", "ochi",
	"kyl", "juu", "joo käy", "självklart", "gärna", "visst", "det går bra", "helt sikkert", "prima", "goed", "is goed", "natuurlijk", "liever niet", "+", "++", "+1", "-", "1", "0", "go ahead", "go for it", "go on", "why not", "sounds good", "of course", "im down", "im in", "fair enough", "i do", "do it", "it works", "works for me",
	"if u want", "as you wish", "as you like", "if you say so", "i suppose", "i suppose so", "suppose so", "guess so", "probably", "probably not", "most likely", "certainly", "count me in", "im out", "skip", "idk", "idk man", "i dont know", "dunno", "depends", "it depends", "lets try", "lets try it", "try it", "ill try", "ill try it", "maybe later", "next time", "not this time", "dont care", "i dont care", "dont mind", "i dont mind", "up to you", "no problem", "no prob", "no worries", "no objections", "va bene", "de acuerdo", "of course not", "y not", "i guess", "i guess so", "if you want", "bien sûr", "je veux bien", "pourquoi pas"]
const SMILES := [":d", ":p", ":o", ":3", ";d", "=d", "xd", "<3", "^^"]
const PART := ["only", "but", "except", "just", "without", "to", "for"]
const WHAT := "where,what,whats,wat,wut,which,why,how,who,whos,explain,info,huh,help,virus,scam,bot,safe,welche,warum,wer,que,qué,quoi,quels,pourquoi,cuales,cuáles,quais,co,jakie,что,какие,зачем,почему,кто"
const HELLO := ["hi", "hey", "helo", "yo", "halo", "hola", "salut", "oi", "ciao", "привет", "wait", "um", "uh", "er", "ok", "so"]
const IT := ["это", "за", "ist", "das", "cest", "est", "esto", "eso", "isso", "questo", "bu"]
# These languages leave no spaces between words.
const WHAT_INSIDE := ["什么", "什麼", "何", "なに", "뭐", "무슨"]
const ABOUT_INSIDE := ["模组", "モッド", "모드", "mod"]
const NONE_HERE := ["没有mod", "没有模组", "没mod"]
# Both with repeated letters taken out.
const ANSWERING := ["if", "say", "type", "pres", "mean", "means"]
# "What do i type", "how do i answer".
const HOW := ["type", "answer", "pres"]
const MARKS := ".,!()[]{}<>*\"“”„«»:;-_/\\~|+=…！。、，「」【】"

const ENGLISH := ["the", "what", "whats", "is", "you", "i", "im", "to", "dont", "please", "this", "are", "do", "why", "yes", "how", "who", "with", "lets", "need", "we"]
# The question in the language somebody writes in, for whoever hasn't answered the English one clearly.
const LANGUAGES := {
	"de": ["ist,das,aber,und,wir,auch,nein,klar,einverstanden,welche,nicht,ich,bitte,danke,kein,keine,warum,ohne", "Dürfen diese Mods an sein: %s? Tippe [Y] für ja, [N] für nein."],
	"fr": ["est,mais,avec,vous,oui,ouais,quoi,pourquoi,quels,daccord,jaccepte,merci,cest,bonjour,salut,sans", "Acceptes-tu ces mods : %s ? Tape [Y] pour oui, [N] pour non."],
	"es": ["pero,esto,eso,los,sí,qué,vale,gracias,acepto,hola,cuales,cuáles,claro", "¿Aceptas estos mods: %s? Escribe [Y] para sí, [N] para no."],
	"pt": ["mas,isso,sim,não,nao,obrigado,quais,aceito,concordo,você,vc,beleza", "Aceita estes mods: %s? Digite [Y] para sim, [N] para não."],
	"it": ["questo,perché,sì,quali,grazie,ciao,accetto,daccordo,senza", "Accetti queste mod: %s? Scrivi [Y] per sì, [N] per no."],
	"pl": ["ale,jest,nie,dlaczego,zgoda,zgadzam,jakie,czemu,dzięki,cześć,jasne,spoko", "Zgadzasz się na te mody: %s? Wpisz [Y] – tak, [N] – nie."],
	"tr": ["ama,bu,evet,hayır,hayir,tamam,olur", "Bu modlar açık olsun mu: %s? Evet için [Y], hayır için [N] yaz."],
	"ru": ["", "Вы согласны на эти моды: %s? Напишите [Y] — да, [N] — нет."],
	"uk": ["", "Ви згодні на ці моди: %s? Напишіть [Y] — так, [N] — ні."],
	"zh": ["", "同意使用这些模组吗：%s？输入 [Y] 同意，[N] 不同意。"],
	"ja": ["", "このMODに同意しますか：%s？ [Y] はい、[N] いいえ を入力してください。"],
	"ko": ["", "이 모드에 동의하시나요: %s? 동의하면 [Y], 아니면 [N]을 입력하세요."],
}

var _code := ""                     # the question there is now, "" for none
var _mods := []                     # names of the mods that a yes from these players could turn on
var _about := {}                    # what TELLS says about them, by name
var _in_battle := false             # whether one of them can change the battle, or only its owner's picture
var _given := []                    # as it was given
var _people := {}                   # Steam number -> what is known about somebody without the manager
var _rounds := {}                   # Steam number -> when they were asked
var _talk := {}                     # Steam number -> when they last said something that was no answer
var _wonder := {}                   # Steam number -> [line, when] of the last question that wasn't about ours
var _count := 0                     # lines heard so far, to tell what came before what
var _now := 0.0
var _out := []                      # our lines that still have to go: {"text", "kind", "ids", "code"}
var _sent := {}                     # the one that Steam hasn't sent back yet
var _late := {}                     # the last one we gave up on. A slow connection may still bring it
var _lost := 0                      # how many went missing in a row
var hidden := false                 # the lobby's page has no chat just now, so nobody could read or answer
var _state := ""                    # what consent.gd says about everybody, also those with the manager
var _state_at := 0.0
var _news := ""                     # the outcome that people here were told
var _news_at := -NEWS_GAP
var _confirmed_at := -CONFIRMS_GAP
var _next := 0.0
var _last_round := -ROUND_GAP
var _question_at := 0.0
var _people_at := 0.0
var _waiting_since := -1.0

static var _words := {}


## The question there is now, or "" when there is none, as during a match.
## `mods`: [{"id", "name", "kind", "asks"}], each mod once.
func question(code: String, mods: Array) -> void:
	if code == _code:
		return
	_code = code
	_question_at = _now
	# What was half asked goes by the old question. Whoever isn't covered by it is asked anew.
	_out = _out.filter(func(o: Dictionary) -> bool: return code != "" and o.kind == "confirm")
	if code == "":
		_sent = {}
		_late = {}
	# Without the mod on their own PC, they can only play along with these two kinds. And what runs online
	# anyway isn't up to them. If that can't be told, their yes counts for it, so they have to hear of it.
	var theirs := mods.filter(func(m: Dictionary) -> bool: return m.kind in ["visual", "host"] and int(m.asks) in [1, 2])
	_mods = theirs.map(func(m: Dictionary) -> String:
		# A part of a mod has the mod's name behind its own.
		var shown := str(m.name).get_slice(" (", 0) if "/" in str(m.id) else str(m.name)
		return clean(shown, MOD_LONGEST, str(m.id)))
	_about = {}
	for i in theirs.size():
		if TELLS.has(str(theirs[i].id)):
			_about[_mods[i]] = TELLS[str(theirs[i].id)]
	_in_battle = theirs.any(func(m: Dictionary) -> bool: return m.kind == "host")


## Everybody in the lobby who has to be asked in chat: [{"id", "name"}]. Whoever leaves is forgotten.
func people(list: Array) -> void:
	if list == _given:
		return                       # called in every frame
	_given = list.duplicate(true)
	var here := {}
	for p in list:
		var id := int(p.id)
		here[id] = true
		var shown := clean(str(p.name), NAME_LONGEST, "a player")
		if _people.has(id):
			_people[id].name = shown
			continue
		_people_at = _now
		_people[id] = {"name": shown, "came": _now, "past": [], "wants": false, "code": "", "asked_at": 0.0, "saw": [], "battle": false, "said": "", "since": 0, "reminded": false,
			"confirm": false, "confirms": 0, "confirmed_at": -CONFIRM_GAP, "hint": false, "hints": 0, "hint_at": 0.0, "hinted_at": -HINT_GAP,
			"part": false, "help": false, "helps": 0, "helped_at": -HELP_GAP, "early": {}, "half": false, "lang": "", "fewer": 0}
	for id in _people.keys():
		if not here.has(id):
			_people.erase(id)


## Somebody has answered this question already, to whoever asked in chat before us. With "" they were only
## asked, and whatever they wrote in between may be lost. So they are reminded sooner.
func knows(id: int, said: String, code: String) -> void:
	if _people.has(id) and _people[id].code == "":
		_people[id].merge({"code": code, "said": said, "asked_at": _now if said != "" else _now - REMIND + REMIND_SOONEST, "saw": _mods, "battle": _in_battle, "since": _count}, true)


## What has come out so far, for everybody in the lobby: "wait", "yes", "no", or "" if that isn't known.
func outcome(state: String) -> void:
	if state != _state:
		_state = state
		_state_at = _now


## Every line of the lobby's chat, also those of people with the manager and our own ones when Steam sends them
## back, with the number that Steam gives as its sender.
func heard(id: int, text: String) -> void:
	_count += 1
	if is_ours(text) and not _people.has(id):
		_is_back(text)
		return
	var line := read(text)
	if line.says != "yes" and line.says != "no":
		_talk[id] = _count
		if _narrow(text).contains("?") and not line.says in ["help", "what"]:
			_wonder[id] = [_count, _now]
	if not _people.has(id):
		return
	var p: Dictionary = _people[id]
	if line.says in ["", "what"] and _asks_about_one(text):
		line.says = "help"
	if ENOUGH.has(clean(text, LONGEST).to_lower().rstrip(".!")) and p.said == "" and p.code != "":
		p.reminded = true
		p.hint = false
		p.help = false
		return
	if line.lang != "":
		p.lang = line.lang
	elif Array(clean(text, LONGEST).to_lower().replace("?", " ").replace("'", "").replace(",", " ").split(" ", false)).any(func(w: String) -> bool: return w in ENGLISH):
		p.lang = ""                  # one "que?" was a joke
	if _code != "" and _asked(p):
		var plain := _bare(text)
		if p.said != "" and (DID_IT.has(plain) or CHANGE.has(plain) or p.said == "yes" and plain == "y" and _now - p.confirmed_at > ASKS_AGAIN and not _others_ask(id)):
			p.confirm = true
			return
		if p.said == "" and _mods.size() > 1 and SOME.has(plain):
			p.part = true
			_hint(id)
			return
		if LATER.has(plain) and line.says == "":
			line.says = "perhaps"
		if not line.says in ["yes", "no"] and p.said == "" and _mods.size() > 1 and _is_part(text):
			p.part = true
			_hint(id)
			return
		if line.letter and _others_ask(id):
			line.sure = false
		_weigh(id, line, not _others_talked(id))
	elif _code == "" and p.said == "yes" and line.says == "no" and _asked(p):
		# The match is about to start, and nobody is asked any more. A no still counts.
		_take(id, "no")
	elif line.says in ["yes", "no", "help"]:
		# Somebody who has left and come back was asked, too, and may be waiting for the next question.
		p.wants = p.wants or (_rounds.has(id) and line.says != "help")
		if p.code == "" and not p.half:
			if line.says == "no":
				answered.emit(id, "", "")    # Another player may have asked them, whose place we took.
			return
		# There is no question just now, because somebody is coming in, or it's only half written.
		p.early = {"line": line, "alone": not _others_talked(id), "at": _now, "half": p.half}
		if line.says == "no":
			_take_back(id)


static func _bare(text: String) -> String:
	return " ".join(clean(_narrow(text).to_lower(), LONGEST).replace("'", "").replace(",", " ").replace(".", " ").replace("!", " ").replace("?", " ").split(" ", false))


## They wrote this when nobody was listening any more, because the match had begun. It doesn't count, but if it looks
## like a yes, they think that they have answered. So they are reminded once more after the match.
func missed(id: int, text: String) -> void:
	if _people.has(id) and _people[id].code != "" and _people[id].said == "" and read(text).says in ["yes", "yes?"]:
		_people[id].reminded = false


func _weigh(id: int, line: Dictionary, alone: bool) -> void:
	var p: Dictionary = _people[id]
	match line.says:
		"no":
			_take(id, "no")
		"yes":
			if p.said == "yes":
				return
			if line.two_ways != "" and p.hinted_at < p.asked_at and (p.lang == "" or p.lang != TWO_WAYS[line.two_ways]):
				_hint(id)
				return
			if _now - p.asked_at >= TOO_SOON and (line.sure or alone):
				_take(id, "yes")
			else:
				_hint(id)
		"no?":
			_hint(id, HINT_AFTER, MOST_HINTS * 2 if p.said == "yes" else MOST_HINTS)
		"yes?":
			if p.said == "":
				_hint(id)
		"perhaps":
			if p.said == "" and alone:
				_hint(id)
		"help":
			_help(id)
		"what":
			# Right after our question that's what they mean, unless somebody has asked them something else.
			if p.said == "" and (alone or (_now - p.asked_at < JUST_ASKED and not _others_ask(id))):
				_help(id)


# "What does tough tanks do", "is more snow heavy?"
func _asks_about_one(text: String) -> bool:
	var plain := clean(_narrow(text).to_lower(), LONGEST)
	return (plain.contains("?") or plain.begins_with("what") or plain.begins_with("how")) and _mods.any(func(m: String) -> bool: return m.length() > 3 and plain.contains(m.to_lower()))


# Whether a line that is no clear answer is about one of the mods alone: "only snow", "yes but no tanks".
func _is_part(text: String) -> bool:
	var words := Array(clean(_narrow(text).to_lower(), LONGEST).replace(",", " ").replace(".", " ").replace("!", " ").split(" ", false))
	if not words.any(func(w: String) -> bool: return w in PART or read(w).says in ["yes", "no"] or _words.not.has(w)):
		return false
	return _mods.any(func(m: String) -> bool: return Array(m.to_lower().split(" ", false)).any(func(n: String) -> bool: return n.length() > 3 and not _words.about.has(n) and n in words))


func tick(now: float) -> void:
	_now = now
	if _code == "":
		return
	_take_early()
	if not _sent.is_empty():
		if now - _sent.at < ECHO:
			return
		_give_up()
	if hidden:
		_out.clear()
		return
	if now < _next:
		return
	if _out.is_empty():
		_plan()
	while not _out.is_empty():
		var o: Dictionary = _out.pop_front()
		o.ids = o.ids.filter(func(id: int) -> bool: return _people.has(id))
		if o.ids.is_empty():
			continue
		_next = now + LINE_GAP
		o.at = now
		_sent = o
		say.emit(o.text)
		return


# Whoever answered while there was no question for a moment, and it is the same one again.
func _take_early() -> void:
	for id in _people.keys():
		var p: Dictionary = _people[id]
		if not p.early.is_empty() and _asked(p):
			var early: Dictionary = p.early
			p.early = {}
			if _now - early.at <= EARLY or early.line.says == "no":
				_weigh(id, early.line, early.alone)


# Our line didn't come back. A question starts anew, anything else is said once more.
func _give_up() -> void:
	_late = _sent
	_sent = {}
	_late.rest = _out.filter(func(o: Dictionary) -> bool: return o.kind in ["ask", "asked"])
	_out = _out.filter(func(o: Dictionary) -> bool: return not o.kind in ["ask", "asked"])
	_lost += 1
	_last_round = _now               # it may only be slow
	if _lost > 2 or not _late.kind in ["confirm", "hint", "help", "remind"]:
		return
	for id in _late.ids:
		if _people.has(id):
			var p: Dictionary = _people[id]
			match _late.kind:
				"confirm":
					p.confirm = p.said != ""
				"hint":
					p.hint = true
				"help":
					p.help = true
				"remind":
					p.reminded = false


func _is_back(text: String) -> void:
	if not _sent.is_empty() and text == _sent.text:
		_arrived()
	elif not _late.is_empty() and text == _late.text and _late.code == _code and _sent.is_empty() and _out.is_empty():
		_sent = _late
		_out = _late.rest
		_late = {}
		_arrived()


# --- What to say next --------------------------------------------------------------------------------

# Whether what they were asked is still the question. If somebody left and came back, it can be an
# older one again that they have answered.
func _asked(p: Dictionary) -> bool:
	var now: bool = p.code != "" and still.call(p.code)
	if now and p.said != "":
		return true
	for n in range(p.past.size() - 1, -1, -1):
		if still.call(p.past[n].code):
			p.code = p.past[n].code
			p.said = p.past[n].said
			p.confirm = false
			return true
	return now


func _plan() -> void:
	if _now - _confirmed_at >= CONFIRMS_GAP:
		for said in ["no", "yes"]:
			var ids := _those(func(p: Dictionary) -> bool: return p.confirm and p.said == said and _asked(p) and _now - p.confirmed_at >= (CONFIRM_GAP if p.confirms < FLIPS else FLIPS_GAP))
			if not ids.is_empty():
				_confirm(ids, said)
				return
	for id in _those(func(p: Dictionary) -> bool: return p.help and _asked(p)):
		_people[id].help = false
		_explain(id)
		return
	var unclear := _those(func(p: Dictionary) -> bool: return p.hint and _asked(p) and _now >= p.hint_at)
	if not unclear.is_empty():
		for id in unclear:
			_people[id].hint = false
			_people[id].hinted_at = _now
		var parts := unclear.filter(func(id: int) -> bool: return _people[id].part)
		if not parts.is_empty():
			for id in parts:
				_people[id].part = false
			_put("hint", parts, ": it's one answer for all of these mods. [Y] all of them may be on, [N] all stay off.")
		unclear = unclear.filter(func(id: int) -> bool: return not id in parts)
		if unclear.is_empty():
			return
		_in_words("hint", unclear, ": is that about the mods? Please type just [Y] or [N].")
		return
	if _mods.is_empty():
		return
	var fresh := _those(func(p: Dictionary) -> bool: return not _asked(p))
	# One line does for all of them, so whoever was asked often is only left out if nobody else is asked.
	if not fresh.any(_may_ask):
		_waiting_since = -1.0
	else:
		if _waiting_since < 0.0:
			_waiting_since = _now
		var again := fresh.all(func(id: int) -> bool: return not _people[id].saw.is_empty())
		var quiet := _now - _question_at >= (SETTLE_AGAIN if again else SETTLE) and _now - _people_at >= SETTLE_PEOPLE
		if _now - _last_round >= ROUND_GAP and (quiet or _now - _waiting_since >= SETTLE_MOST):
			_waiting_since = -1.0
			_ask(fresh)
			return
	if _tell_news() or _tell_fewer():
		return
	var silent := _those(func(p: Dictionary) -> bool: return _asked(p) and p.said == "" and not p.reminded and (_now - p.asked_at >= REMIND
		or (_now - p.asked_at >= REMIND_SOONEST and _count - p.since >= OUT_OF_SIGHT)))
	if not silent.is_empty():
		for id in silent:
			_people[id].reminded = true
		_in_words("remind", silent, ": would you like to consent to the mods (%s)? Type [Y] or [N].")


func _confirm(ids: Array, said: String) -> void:
	_confirmed_at = _now
	for id in ids:
		_people[id].confirm = false
		_people[id].confirmed_at = _now
		_people[id].confirms += 1
	if said == "no":
		_put("confirm", ids, ": no, noted. These mods stay off, everybody can still play. Type Y to change your mind.")
		return
	var so: String = {"yes": " All agreed, so they can be on.", "no": " Somebody said no: they stay off.",
		"wait": " Others still have to answer."}.get(_state, "")
	if _state == "yes":
		_news = "yes"
	# Longer, and a name would be cut to fit.
	_put("confirm", ids, ": yes, noted, for every match here.%s Type N to change your mind." % so)


# People without the manager don't see what the others answered, so they hear how it ended.
func _tell_news() -> bool:
	if _state == _news or _now - _state_at < NEWS_AFTER or _now - _news_at < NEWS_GAP or not _people.values().all(_asked):
		return false
	if _state == "yes":
		_put("news", [], " Everybody agreed, so these mods can be on: %s. Type N to change your mind.", _people.keys())
	elif _state == "no" and _news == "yes" and not _people.values().any(func(p: Dictionary) -> bool: return p.said == "no"):
		_put("news", [], " Somebody changed their mind, so these mods stay off. Everybody can still play.", _people.keys())
	else:
		if _state == "no":
			_news = _state
		return false
	_news = _state
	_news_at = _now
	return true


# Somebody said no, perhaps because of one mod, and it was turned off for them. Their no still counts.
func _tell_fewer() -> bool:
	if _now - _question_at < SETTLE_AGAIN:
		return false
	var ids := _those(func(p: Dictionary) -> bool: return _asked(p) and p.said == "no" and p.fewer < MOST_FEWER and p.saw.any(func(m: String) -> bool: return not m in _mods))
	if ids.is_empty():
		return false
	for id in ids:
		_people[id].fewer += 1
		_people[id].saw = _people[id].saw.filter(func(m: String) -> bool: return m in _mods)
	_put("fewer", ids, ": fewer mods now, only %s. Type Y if they may be on. Your no still counts until then.")
	return true


# For somebody who asks what this is.
func _explain(id: int) -> void:
	_people[id].helped_at = _now
	var lines := _in_lines(_mods, LONGEST - TAG.length() - 12)
	if lines.size() == 1:
		_put("help", [], " These mods need everybody's yes: %s. You don't have to install anything.", [id])
	else:
		_put("help", [], " %d mods need everybody's yes. You don't have to install anything." % _mods.size(), [id])
		for text in lines:
			_put("help", [], " " + text, [id])
	_tell(_mods, [id], "help")
	if _people[id].lang != "":
		_in_words("help", [id], "")
	elif _in_battle:
		_put("help", [id], ": [Y] they can change this battle for everyone. [N] they stay off and you can still play.")
	else:
		_put("help", [id], ": [Y] their owners may use them, meant only to change what they see. [N] they stay off.")


# Together in English, and one by one to whoever has written in a language we have the question in.
func _in_words(kind: String, ids: Array, english: String) -> void:
	var others := ids.filter(func(id: int) -> bool: return _people[id].lang == "")
	if not others.is_empty():
		_put(kind, others, english)
	for id in ids:
		if _people[id].lang != "":
			_put(kind, [id], ": " + LANGUAGES[_people[id].lang][1], [id], _mods, false)


func _may_ask(id: int) -> bool:
	_rounds[id] = _rounds.get(id, []).filter(func(at: float) -> bool: return _now - at < ROUNDS_IN)
	if _rounds[id].size() < MOST_ROUNDS or _people[id].wants:
		return true
	# Others come and go, and this one can't answer without being asked.
	return _now - _people[id].came >= PATIENT and _now - _rounds[id][-1] >= PATIENT


func _ask(ids: Array) -> void:
	_last_round = _now
	_news = ""
	for id in ids:
		_rounds.get_or_add(id, []).append(_now)
	# Whoever has read about these mods already gets one line. The others see it too, but it's meant for all of them.
	var all := ids.size() == _people.size()
	if ids.all(func(id: int) -> bool: return _people[id].saw == _mods):
		var again := "nce more, because a mod changed: do you consent to %s? Type [Y] or [N]."
		if all:
			_put("asked", [], " O" + again, ids)
		else:
			_put("asked", ids, ": o" + again)
		return
	# They know what this is about, so one line will do, with the mods first that they haven't read about.
	if ids.all(func(id: int) -> bool: return not _people[id].saw.is_empty() and (_people[id].battle or not _in_battle)):
		var new := _mods.filter(func(m: String) -> bool: return not ids.all(func(id: int) -> bool: return m in _people[id].saw))
		_tell(new, ids)
		_put("asked", [] if all else ids, "%s mods have changed. Do you consent to %%s? Type [Y] or [N]." % (" The" if all else ": the"), ids,
			new + _mods.filter(func(m: String) -> bool: return not m in new))
		return
	var fits := ", ".join(PackedStringArray(_mods)).length() <= LONGEST - TAG.length() - 33
	_put("ask", [], " This is a modded lobby. Mods: %s." if fits else " This is a modded lobby. Mods: %s. Type MODS to see all.", ids)
	_tell(_mods, ids)
	_put("ask", [], " They can change this battle for everyone. Nothing is installed on your PC." if _in_battle
		else " They are meant to change only what their owners see. Nothing is installed on your PC.", ids)
	# With names only if somebody else in the chat isn't asked.
	if all:
		_put("asked", [], " Would you like to consent? Type [Y] or [N]. N or no answer: these mods stay off, you can still play.", ids)
	else:
		_put("asked", ids, ": would you like to consent? Type [Y] or [N]. N or no answer: they stay off, you can still play.")


# What a part of a mod does, before anybody is asked about it.
func _tell(mods: Array, ids: Array, kind := "ask") -> void:
	for name in mods:
		for line in _about.get(name, []):
			_put(kind, [], line, ids)


# `named`: whose names stand in front. `ids`: whom it is for, if those are others. "%s" becomes the mods.
func _put(kind: String, named: Array, rest: String, ids := named, mods := _mods, in_english := true) -> void:
	var text := TAG
	var with_mods := rest.contains("%s")
	if not named.is_empty():
		var room := LONGEST - TAG.length() - 1 - rest.length()
		text += " " + _list(named.map(func(id: int) -> String: return _people[id].name), room - 10 if with_mods else room, "players")
	if with_mods:
		rest = rest.replace("%s", _list(mods, LONGEST - text.length() - rest.length() + 2, "mods" if in_english else ""))
	_out.append({"kind": kind, "ids": ids, "text": text + rest, "code": _code, "mods": _mods, "battle": _in_battle})


# All names in a few lines, as a list that was cut hides what somebody agrees to.
static func _in_lines(names: Array, room: int) -> Array:
	var out := []
	var left := names.duplicate()
	while not left.is_empty() and out.size() < MOST_LIST_LINES:
		var text: String = left.pop_front()
		while not left.is_empty() and text.length() + 2 + left[0].length() <= room:
			text += ", " + left.pop_front()
		out.append(text)
	if not left.is_empty():
		out[-1] += " +%d more" % left.size()
	return out


# As many as fit, then how many more there are. `many`: what they are, in English, or "" for a line in another language.
# Always something, however little room there is.
static func _list(names: Array, room: int, many: String) -> String:
	for n in range(names.size(), 0, -1):
		var left := names.size() - n
		var text := ", ".join(PackedStringArray(names.slice(0, n))) + ((" and %d more" if many != "" else " (+%d)") % left if left > 0 else "")
		if text.length() <= room:
			return text
	return (("%d %s" % [names.size(), many]).strip_edges() if names.size() > 1 else str(names[0])).left(room)


# --- Answers ----------------------------------------------------------------------------------------

# Our line is in the chat, so from here on it can be answered.
func _arrived() -> void:
	# First, because an answer can end the question right here.
	var o := _sent
	_sent = {}
	_lost = 0
	for id in o.ids:
		if not _people.has(id):
			continue
		var p: Dictionary = _people[id]
		if o.kind == "ask":
			p.half = true
			continue
		p.since = _count
		if o.kind != "asked":
			continue
		var early: Dictionary = p.early
		p.merge({"code": o.code, "asked_at": _now, "saw": o.mods, "battle": o.battle, "said": "", "reminded": false, "confirm": false, "confirms": 0, "hint": false, "hints": 0, "help": false, "helps": 0,
			"half": false, "early": {}, "wants": false}, true)
		if early.is_empty() or _now - early.at > EARLY:
			continue
		# Typed before this line was there. A no is never wrong, a yes is asked back.
		if early.line.says == "no":
			_take(id, "no")
		elif early.line.says == "help":
			_help(id)
		elif early.half:
			_hint(id, HINT_LATER)
	if o.kind == "asked":
		asked.emit(o.ids, o.code)


func _others_talked(id: int) -> bool:
	for other in _talk:
		if other != id and _talk[other] > _people[id].since:
			return true
	return false


# "Everyone ready?" - "y". The letter alone doesn't say which of the two questions it answers.
func _others_ask(id: int) -> bool:
	return _wonder.keys().any(func(other: int) -> bool: return other != id and _wonder[other][0] > _people[id].since and _now - _wonder[other][1] < THEIR_QUESTION)


func _take(id: int, said: String) -> void:
	var p: Dictionary = _people[id]
	p.hint = false
	p.help = false
	if p.said == said:
		return
	p.said = said
	p.confirm = true
	# As in `consent.gd`: a no takes back every yes before it.
	p.past = p.past.filter(func(a: Dictionary) -> bool: return a.code != p.code and (said == "yes" or a.said == "no")).slice(1 - MOST_PAST)
	p.past.append({"code": p.code, "said": said})
	answered.emit(id, said, p.code)


# A no while they aren't asked anything, as when whoever had the mods has just left. No older yes may
# come back after that.
func _take_back(id: int) -> void:
	var p: Dictionary = _people[id]
	if p.said != "yes" and not p.past.any(func(a: Dictionary) -> bool: return a.said == "yes"):
		return
	answered.emit(id, "", p.code)
	p.merge({"past": [], "said": "", "confirm": false}, true)


func _hint(id: int, after := HINT_AFTER, most := MOST_HINTS) -> void:
	var p: Dictionary = _people[id]
	if not p.hint and p.hints < most:
		p.hints += 1
		p.hint = true
		p.hint_at = maxf(_now + after, p.hinted_at + HINT_GAP)


func _help(id: int) -> void:
	var p: Dictionary = _people[id]
	if not p.help and p.helps < MOST_HELPS and _now - p.helped_at >= HELP_GAP:
		p.helps += 1
		p.help = true
		p.hint = false


func _those(which: Callable) -> Array:
	return _people.keys().filter(func(id: int) -> bool: return which.call(_people[id]))


# --- Reading ----------------------------------------------------------------------------------------

## Whether a line starts like ours. Only together with who sent it does that say that it is ours.
static func is_ours(text: String) -> bool:
	return text.begins_with(TAG + " ")


## {"says", "sure": bool, "lang": a key of LANGUAGES or "", "letter": sure only because of a "y",
## "two_ways": the word if it is a yes in one language only, "about": whether it names the mods}. `says` is "yes" or "no" for a clear answer, "yes?" or "no?"
## if it has such a word and isn't one, "perhaps" for what only might be an answer, "help" for a question
## about the mods, "what" for a short question that may be about ours, and "" for everything else.
static func read(text: String) -> Dictionary:
	if _words.is_empty():
		var lists := {"yes": YES, "no": NO, "not": NOT, "filler": FILLER, "soft": SOFT, "sure": SURE, "about": ABOUT, "perhaps": PERHAPS, "what": WHAT, "approves": APPROVES, "still_no": STILL_NO, "polite": POLITE}
		for lang in LANGUAGES:
			lists[lang] = LANGUAGES[lang][0]
		for part in lists:
			var all := {}
			for w in lists[part].split(",", false):
				all[_short(w)] = true
			_words[part] = all
	if text.length() > LONGEST:
		return {"says": "", "sure": false, "lang": "", "letter": false, "two_ways": "", "about": false}
	var plain := clean(_narrow(text).to_lower(), LONGEST)
	for m in "'’`´":
		plain = plain.replace(m, "")
	for m in SMILES:
		if plain.ends_with(m) or plain.contains(m + " "):
			plain = plain.replace(m, " ")
	plain = _without_faces(plain)
	var asks := plain.contains("?")
	var whole := " ".join(plain.replace("?", " ").split(" ", false)).rstrip(".!")
	plain = whole
	for m in MARKS:
		plain = plain.replace(m, " ")
	var words := Array(plain.split(" ", false)).filter(func(w: String) -> bool: return not _is_laughter(w)).map(func(w: String) -> String: return w if w in AGAINST else _short(w))
	var out := {"says": "", "sure": words.any(func(w: String) -> bool: return _words.sure.has(w)), "lang": _language(words, plain), "letter": not words.any(func(w: String) -> bool: return w != "y" and _words.sure.has(w)), "two_ways": "", "about": words.any(func(w: String) -> bool: return _words.about.has(w))}
	var easy := whole.replace(",", "")
	if LOST.has(easy):
		out.says = "help"
		out.sure = false
		out.lang = LOST[easy]
		return out
	out.says = _meaning(words, whole, asks)
	if out.says == "yes" and (TWO_WAYS.has(words[0]) or not words.any(func(w: String) -> bool: return _words.yes.has(w) and not TWO_WAYS.has(w))):
		for w in words:
			if TWO_WAYS.has(w):
				out.two_ways = w
	out.sure = out.sure and out.says == "yes"
	return out


static func _meaning(words: Array, whole: String, asks: bool) -> String:
	var about := words.any(func(w: String) -> bool: return _words.about.has(w))
	var wonders := words.any(func(w: String) -> bool: return _words.what.has(w)) or ("was" in words and "ist" in words)
	if WHAT_INSIDE.any(func(w: String) -> bool: return whole.contains(w)):
		return "help" if ABOUT_INSIDE.any(func(w: String) -> bool: return whole.contains(w)) else ("what" if whole.length() <= 8 else "")
	var yes := false
	var no := false
	var turned := 0
	var rest := PackedStringArray()      # without the words that change nothing
	var other := 0
	var soft := 0
	var approves := 0
	var again := 0
	var clear := words.any(func(w: String) -> bool: return (_words.yes.has(w) or _words.no.has(w)) and not TWO_WAYS.has(w))
	for w in words:
		if _words.polite.has(w) and (clear or not _words.yes.has(w)):
			continue
		if _words.yes.has(w):
			yes = true
		elif _words.no.has(w):
			no = true
		elif _words.not.has(w) or (about and w in AGAINST):
			turned += 1
		elif _words.filler.has(w) or _words.about.has(w):
			continue
		elif _words.soft.has(w):
			soft += 1
		elif _words.approves.has(w):
			approves += 1
		else:
			other += 1
			if _words.still_no.has(w) and (w != "mind" or "changed" in words):
				again += 1
		rest.append(w)
	if not yes or no:
		other += approves
	if not yes:
		other -= words.count("we") + words.count("us") + (again if no != (turned == 1) else 0)
	if NEITHER.any(func(n: String) -> bool: return _short(n) == " ".join(rest)):
		return ""
	if whole == "mods":
		return "help"
	if whole in ["changed my mind", "i changed my mind"]:
		return "no?"
	if NO_LINES.has(whole) and not asks:
		return "no"
	if WHAT_LINES.has(whole):
		return "what"
	if words.size() <= 7 and WORRIED.any(func(w: String) -> bool: return w in words) and words.any(func(w: String) -> bool: return w in WORRIES):
		return "help" if about else "what"
	if words.size() <= 3 and about and not yes and not no and ("list" in words or "show" in words):
		return "help"
	if not yes and not no and (about or words.any(func(w: String) -> bool: return w in THEM)):
		var off := words.any(func(w: String) -> bool: return w == "off" or w in TURN_OFF)
		var on := words.any(func(w: String) -> bool: return w == "on" or w in TURN_ON)
		if off != on and words.all(func(w: String) -> bool: return w in ["on", "off"] or w in TURN_ON or w in TURN_OFF or w in THEM or w in HANDLING or w == "do" or _words.not.has(w)):
			if words.any(func(w: String) -> bool: return _words.not.has(w)):
				return "no?"
			return "yes?" if on else ("no?" if asks or words[0] in ["can", "you"] else "no")
	if PERHAPS_LINES.has(whole):
		return "perhaps"
	if NONE_HERE.has(whole) or (not yes and words.any(func(w: String) -> bool: return w in HAVING) and (about or "instal" in words or "download" in words)):
		return "help"
	var answers := words.any(func(w: String) -> bool: return w in ANSWERING)
	if wonders and (about or ((yes or no) and answers) or (words.size() <= 6 and HOW.any(func(w: String) -> bool: return w in words))):
		return "help"
	if not yes and not no and turned == 0:
		if about and asks:
			return "help"
		var only := Array(rest).all(func(w: String) -> bool: return _words.what.has(w) or w in IT or w in HELLO or w == "was")
		if (wonders and words.size() <= 5 and only) or (words.is_empty() and asks):
			return "what"
		if not rest.is_empty() and Array(rest).all(func(w: String) -> bool: return _words.perhaps.has(w)):
			return "yes?" if about else "perhaps"
		return "perhaps" if whole.length() == 1 and not words.is_empty() and not whole.is_valid_int() else ""
	if not yes and not no:
		if not about:
			return "perhaps" if other == 0 else ""
		return "no" if turned == 1 and other == 0 and not asks else "no?"
	# In a longer sentence the word means something else.
	if words.size() > 5 and (asks or other > 0 or soft > 0) and not about and not "y" in words and not "n" in words:
		return ""
	var unclear := "no?" if no or turned > 0 else "yes?"
	if asks or other > 0 or (yes and soft > 0):
		return unclear
	if turned > 0:
		return "no" if yes != no and turned == 1 else unclear
	if yes and no:
		# "не согласен", "nie zgadzam się"
		return "no" if rest.size() == 2 and rest[0] in NO_AS_NOT else unclear
	# "im fine" and "thats ok" are also what somebody says who'd rather not.
	if words[0] in ASKING or (yes and words[0] in ["im", "its", "it", "thats", "that"] and not "with" in words and not about):
		return unclear
	# "I can agree" is one letter away from "can't".
	if yes and "can" in words and words[0] == "i":
		return unclear
	if yes and not about and not "with" in words and not words.any(func(w: String) -> bool: return w != "y" and _words.sure.has(w) or w in ["alow", "alowed"]):
		var elsewhere := words.any(func(w: String) -> bool: return w in ELSEWHERE) and not (words.has("thank") and words.count("you") == 1)
		if elsewhere or words[0] == "al" or whole == "y me":
			return unclear
	return "no" if no else "yes"


# A guess at the language, only from what surely belongs to one.
static func _language(words: Array, text: String) -> String:
	var kanji := false
	var cyrillic := false
	var before := 0
	for c in text:
		var n := c.unicode_at(0)
		# One such letter alone is part of a face, like ¯\\_(ツ)_/¯ and щ(゚Д゚щ).
		var two := absi(n - before) < 0x100
		before = n
		if n >= 0x3041 and n <= 0x30fe and two:
			return "ja"
		if (n >= 0xac00 and n <= 0xd7a3) or (n >= 0x3131 and n <= 0x318e):
			return "ko"
		if c in "іїєґ":
			return "uk"
		kanji = kanji or (n >= 0x4e00 and n <= 0x9fff)
		cyrillic = cyrillic or (n >= 0x400 and n <= 0x4ff and two)
	if kanji or cyrillic:
		return "zh" if kanji else "ru"
	for lang in LANGUAGES:
		if words.any(func(w: String) -> bool: return _words[lang].has(w)):
			return lang
	return ""


# "jajaja", "хахаха", and "kkkk" in Brazil. None of it is a yes.
static func _is_laughter(word: String) -> bool:
	for c in ["k", "w", "ㅋ", "ㅎ", "x"]:
		if word.count(c) == word.length() and word.length() >= (3 if c.unicode_at(0) < 128 else 1):
			return true
	for pair in ["ha", "ja", "he", "ха", "хе", "ах", "rs", "hu"]:
		if word.count(pair[0]) >= 2 and word.count(pair[1]) >= 2 and word.count(pair[0]) + word.count(pair[1]) == word.length():
			return true
	return false


# Yellow faces and the like say nothing here. A thumb or a tick does.
static func _without_faces(text: String) -> String:
	var out := ""
	for c in text:
		var n := c.unicode_at(0)
		out += " " if (n >= 0x1f300 or (n >= 0x2600 and n <= 0x27bf)) and n < 0x20000 and not c in "👍👎👌🆗✅❌✔✖" else c
	return out


# Wide letters, as Chinese and Japanese keyboards write them, are the same letters.
static func _narrow(text: String) -> String:
	var out := ""
	for c in text:
		var n := c.unicode_at(0)
		out += String.chr(n - 0xfee0) if n >= 0xff01 and n <= 0xff5e else c
	return out


static func _short(word: String) -> String:
	var out := ""
	for c in word:
		if not out.ends_with(c):
			out += c
	return out


## A stranger's text, made fit for one line: no control or invisible characters, and no brackets like in our tag.
static func clean(text: String, longest: int, instead := "") -> String:
	var out := ""
	for c in text.left(400):
		var n := c.unicode_at(0)
		if n < 32 or (n >= 127 and n < 160) or n == 0x2028 or n == 0x2029:
			out += " "
		elif (n >= 0x200b and n <= 0x200f) or (n >= 0x202a and n <= 0x202e) or (n >= 0x2060 and n <= 0x206f) or n == 0xfeff or n == 0xfe0f \
				or n == 0xad or n == 0x61c or (n >= 0x1f3fb and n <= 0x1f3ff):
			continue
		elif c == "[" or c == "]":
			out += " "
		else:
			out += c
	out = " ".join(out.split(" ", false)).left(longest).strip_edges()
	return out if out != "" else instead
