// The languages that Dost understands, from crates/core/src/languages.rs. `speaks` is true where Dost also answers by voice.
// `ask` is the permission question "I am about to click Send. Should I go ahead?" as Sarvam translates it (`by` names the model).
// It is machine translation, the same that the app shows. Made by a script on 25 December 2026. Do not edit a sentence by hand.
export const QUESTION = "I am about to click Send. Should I go ahead?";
export const LANGUAGES = [
  {
    "code": "hi-IN",
    "name": "Hindi",
    "native": "हिन्दी",
    "speaks": true,
    "ask": "मैं भेजने के लिए क्लिक करने वाली हूँ। क्या मैं आगे बढ़ सकती हूँ?",
    "by": "mayura:v1"
  },
  {
    "code": "en-IN",
    "name": "English",
    "native": "English",
    "speaks": true,
    "ask": "I am about to click Send. Should I go ahead?",
    "by": null
  },
  {
    "code": "bn-IN",
    "name": "Bengali",
    "native": "বাংলা",
    "speaks": true,
    "ask": "আমি এখনই পাঠানোর জন্য ক্লিক করব। আমি কি এগিয়ে যেতে পারি?",
    "by": "mayura:v1"
  },
  {
    "code": "ta-IN",
    "name": "Tamil",
    "native": "தமிழ்",
    "speaks": true,
    "ask": "நான் அனுப்பச் செல்லுகிறேன். நான் தொடரலாமா?",
    "by": "mayura:v1"
  },
  {
    "code": "te-IN",
    "name": "Telugu",
    "native": "తెలుగు",
    "speaks": true,
    "ask": "నేను పంపింపు బటన్‌ను నొక్కబోతున్నాను. నేను కొనసాగించనా?",
    "by": "mayura:v1"
  },
  {
    "code": "mr-IN",
    "name": "Marathi",
    "native": "मराठी",
    "speaks": true,
    "ask": "मी पाठविण्यासाठी क्लिक करणार आहे. मी पुढे जावे का?",
    "by": "mayura:v1"
  },
  {
    "code": "gu-IN",
    "name": "Gujarati",
    "native": "ગુજરાતી",
    "speaks": true,
    "ask": "હું મોકલી આપવા જઈ રહી છું. શું હું આગળ વધી શકું?",
    "by": "mayura:v1"
  },
  {
    "code": "kn-IN",
    "name": "Kannada",
    "native": "ಕನ್ನಡ",
    "speaks": true,
    "ask": "ನಾನು ಕಳುಹಿಸು ಬಟನ್ ಒತ್ತಲು ಸಿದ್ಧಳಾಗುತ್ತಿದ್ದೇನೆ. ನಾನು ಮುಂದುವರಿಸಬಹುದೇ?",
    "by": "mayura:v1"
  },
  {
    "code": "ml-IN",
    "name": "Malayalam",
    "native": "മലയാളം",
    "speaks": true,
    "ask": "ഞാൻ അയയ്ക്കാനുള്ള ബട്ടൺ ക്ലിക്ക് ചെയ്യാൻ പോകുകയാണ്. ഞാൻ തുടരട്ടെ?",
    "by": "mayura:v1"
  },
  {
    "code": "pa-IN",
    "name": "Punjabi",
    "native": "ਪੰਜਾਬੀ",
    "speaks": true,
    "ask": "ਮੈਂ 'ਸੈਂਡ' 'ਤੇ ਕਲਿੱਕ ਕਰਨ ਵਾਲੀ ਹਾਂ। ਕੀ ਮੈਂ ਅੱਗੇ ਵਧ ਸਕਦੀ ਹਾਂ?",
    "by": "mayura:v1"
  },
  {
    "code": "or-IN",
    "name": "Odia",
    "native": "ଓଡ଼ିଆ",
    "speaks": true,
    "ask": "ମୁଁ ପଠ କରିବାକୁ କ୍ଲିକ୍‌ କରିବାକୁ ଯାଉଛି। ମୁଁ ଆଗକୁ ବଢ଼ିପାରିବି କି?",
    "by": "mayura:v1"
  },
  {
    "code": "as-IN",
    "name": "Assamese",
    "native": "অসমীয়া",
    "speaks": false,
    "ask": "মই প্ৰেৰণ কৰিবলৈ ক্লিক কৰিবলৈ ওলাইছো। মই আগবাঢ়িব লাগে নেকি?",
    "by": "sarvam-translate:v1"
  },
  {
    "code": "ur-IN",
    "name": "Urdu",
    "native": "اردو",
    "speaks": false,
    "ask": "میں بھیجنے پر کلک کرنے والی ہوں۔ کیا مجھے آگے بڑھنا چاہیے؟",
    "by": "sarvam-translate:v1"
  },
  {
    "code": "ne-IN",
    "name": "Nepali",
    "native": "नेपाली",
    "speaks": false,
    "ask": "म पठाउन क्लिक गर्न लागेको छु। के म अगाडि बढ्नु पर्ने हो?",
    "by": "sarvam-translate:v1"
  },
  {
    "code": "kok-IN",
    "name": "Konkani",
    "native": "कोंकणी",
    "speaks": false,
    "ask": "हांव सेंड क्लिक करपाक वता. हांव फुडें वचूंक जाय?",
    "by": "sarvam-translate:v1"
  },
  {
    "code": "ks-IN",
    "name": "Kashmiri",
    "native": "کٲشُر",
    "speaks": false,
    "ask": "بہٕ چھس سوزنہٕ پٮ۪ٹھ کلک کرنہٕ وٲلۍ۔ کیٛاہ مےٚ گژھہٕ برٛۄنٛہہ گژھُن؟",
    "by": "sarvam-translate:v1"
  },
  {
    "code": "sd-IN",
    "name": "Sindhi",
    "native": "سنڌي",
    "speaks": false,
    "ask": "मां मोकिलण ते क्लिक करण वारी आहियां। छा मूंखे अॻिते वधणु घुरिजे?",
    "by": "sarvam-translate:v1"
  },
  {
    "code": "sa-IN",
    "name": "Sanskrit",
    "native": "संस्कृतम्",
    "speaks": false,
    "ask": "अहं प्रेषयितुं क्लिक् कर्तुं उद्यता अस्मि। अग्रे गच्छामि वा?",
    "by": "sarvam-translate:v1"
  },
  {
    "code": "sat-IN",
    "name": "Santali",
    "native": "ᱥᱟᱱᱛᱟᱲᱤ",
    "speaks": false,
    "ask": "ᱤᱧ ᱫᱚ ᱵᱷᱮᱡᱟ ᱨᱮ ᱠᱞᱤᱠ ᱞᱟᱹᱜᱤᱫ ᱤᱧ ᱥᱟᱯᱲᱟᱜ ᱠᱟᱱᱟ ᱾ ᱪᱮᱫ ᱤᱧ ᱞᱟᱦᱟ ᱤᱧ ᱪᱟᱞᱟᱜᱼᱟ ?",
    "by": "sarvam-translate:v1"
  },
  {
    "code": "mni-IN",
    "name": "Manipuri",
    "native": "ꯃꯤꯇꯩꯂꯣꯟ",
    "speaks": false,
    "ask": "ꯑꯩ ꯁꯦꯟꯗ ꯀ꯭ꯂꯤꯛ ꯇꯧꯔꯒꯦ ꯫ ꯃꯥꯡꯂꯣꯃꯗ ꯆꯠꯂꯒꯗ꯭ꯔꯥ?",
    "by": "sarvam-translate:v1"
  },
  {
    "code": "brx-IN",
    "name": "Bodo",
    "native": "बड़ो",
    "speaks": false,
    "ask": "आं दैथायहरनो थुंनो नागिरगासिनो दं। आं आवगायलांनो नांगौ नामा?",
    "by": "sarvam-translate:v1"
  },
  {
    "code": "mai-IN",
    "name": "Maithili",
    "native": "मैथिली",
    "speaks": false,
    "ask": "हम भेजबाक लेल क्लिक करबाक लेल तैयार छी। की हम आगू बढ़ू?",
    "by": "sarvam-translate:v1"
  },
  {
    "code": "doi-IN",
    "name": "Dogri",
    "native": "डोगरी",
    "speaks": false,
    "ask": "में भेजने आस्तै क्लिक करने आह्‌ली आं। क्या मिगी अग्गें बधना चाहिदा?",
    "by": "sarvam-translate:v1"
  }
];
