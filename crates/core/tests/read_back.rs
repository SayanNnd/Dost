//! The message to the family that Dost reads back in the language of the user. No network: Mayura gave most of these translations on 28 December 2026.
use dost_core::agent::read_back::{foreign, kept};

#[test]
fn a_translation_with_the_same_facts_is_read_back() {
    for (code, text, told) in [
        (
            "bn-IN",
            "Hi Rahul, I will reach Delhi on Sunday at 5:30 PM. Please pick me up from the station. Nani",
            "নমস্কার রাহুল, আমি রবিবার সন্ধ্যা 5:30 টায় দিল্লিতে উপস্থিত হব। আমাকে স্টেশন থেকে নিয়ে আসবেন। দিদিমা",
        ),
        (
            "hi-IN",
            "Asha, the doctor's appointment is on 5 January at 11 AM at Apollo Hospital, Salt Lake.",
            "आशा, डॉक्टर का अपोलो अस्पताल, साल्ट लेक में 5 जनवरी को प्रातः 11 बजे अपॉइंटमेंट है।",
        ),
        ("mr-IN", "I have sent Rs. 2,500 to Priya. Her number is 98300 12345.", "मी प्रियाला 2,500 रुपये पाठवले आहेत. तिचा क्रमांक 98300 12345 आहे."),
        (
            "bn-IN",
            "The gas man came at 7 am today. He took 1,150 rupees and will come again on Wednesday.",
            "গ্যাসম্যান আজ সকাল 7টায় এসেছিলেন। সে 1,150 টাকা নিয়ে গেছে এবং বুধবার আবার আসবে।",
        ),
        (
            "gu-IN",
            "Please send the papers to asha.sen@example.in before 31 December. The link is https://example.in/form?id=42",
            "31 ડિસેમ્બર પહેલાં પેપર્સ asha.sen@example.in પર મોકલો. લિંક https://example.in/form?id=42 છે.",
        ),
        (
            "kn-IN",
            "Tell Imran that I cannot come tomorrow. My knee hurts a little. Call me at 8 PM.",
            "ಇಮ್ರಾನ್‌ಗೆ ಹೇಳಿ ನಾಳೆ ನಾನು ಬರಲು ಸಾಧ್ಯವಿಲ್ಲ ಎಂದು. ನನ್ನ ಮೊಣಕಾಲು ಸ್ವಲ್ಪ ನೋಯುತ್ತಿದೆ. ರಾತ್ರಿ 8 ಗಂಟೆಗೆ ನನಗೆ ಕರೆ ಮಾಡಿ.",
        ),
        (
            "te-IN",
            "Mr. Chatterjee from flat 4B says that the water will not come from 10 to 12 on Friday.",
            "ఫ్లాట్ 4బి నుండి మిస్టర్ చాటర్జీ మాట్లాడుతూ శుక్రవారం నాడు 10 నుండి 12 వరకు నీరు రాదని చెప్పారు.",
        ),
        // The other direction, with the digits of Bengali.
        ("en-IN", "আমি রবিবার বিকেল ৫টায় আসব, রাহুলকে বলে দিও।", "I will come on Sunday at 5 pm, so please inform Rahul."),
    ] {
        assert_eq!(kept(text, told, code).as_deref(), Some(told), "{text}");
    }
}

#[test]
fn a_wrong_number_day_or_time_is_never_read_back() {
    for (code, text, told) in [
        // 983000 is not 98300.
        ("bn-IN", "I have sent Rs. 2,500 to Priya. Her number is 98300 12345.", "প্রিয়াকে 2,500 টাকা প্রেরণ করেছি। তার নম্বর 983000 12345।"),
        // "one thousand fifteen" for 1,150.
        (
            "od-IN",
            "The gas man came at 7 am today. He took 1,150 rupees and will come again on Wednesday.",
            "ଗ୍ୟାସ୍‌ ମ୍ୟାନ୍‌ ଆଜି ସକାଳ 7ଟାରେ ଆସିଲେ। ସେ ଗୋଟିଏ ହଜାର ପନ୍ଦର ଟଙ୍କା ନେଇଛନ୍ତି ଏବଂ ବୁଧବାର ଦିନ ପୁନର୍ବାର ଆସିବେ।",
        ),
        // Right, but in words. Then Sarvam 105B translates.
        ("te-IN", "I have sent Rs. 2,500 to Priya. Her number is 98300 12345.", "ప్రియాకు రెండు వేల ఐదు వందల రూపాయలు పంపించాను. ఆమె నంబరు 98300 12345."),
        // Another day, another half of the day, another link, a new number, and no translation at all.
        ("hi-IN", "Come on Sunday at 5 PM. The link is https://example.in/a", "सोमवार शाम 5 बजे आइए। लिंक https://example.in/a है।"),
        ("hi-IN", "Come on Sunday at 5 PM. The link is https://example.in/a", "रविवार सुबह 5 बजे आइए। लिंक https://example.in/a है।"),
        ("hi-IN", "Come on Sunday at 5 PM. The link is https://example.in/a", "रविवार शाम 5 बजे आइए। लिंक https://example.in/b है।"),
        ("hi-IN", "Come on Sunday at 5 PM. The link is https://example.in/a", "रविवार शाम 5 बजे 2 लोग आइए। लिंक https://example.in/a है।"),
        ("hi-IN", "Come on Sunday at 5 PM. The link is https://example.in/a", "Come on Sunday at 5 PM. The link is https://example.in/a"),
    ] {
        assert_eq!(kept(text, told, code), None, "{told}");
    }
}

#[test]
fn a_name_that_the_translation_lost_stands_at_the_end() {
    let (text, told) = ("Please send 2 packets to Priya and one to Asha.", "कृपया 2 पैकेट आशा को और 1 अपनी बहन को भेजिए।");
    assert_eq!(kept(text, told, "hi-IN").unwrap(), format!("{told} (Priya)"));
    // Tamil writes the h of Rahul as a k. Then the name comes a second time, as the message has it.
    let (text, told) = ("Tell Rahul that I am at home.", "நான் வீட்டில் இருக்கிறேன் என்று ராகுலிடம் சொல்லுங்கள்.");
    assert_eq!(kept(text, told, "ta-IN").unwrap(), format!("{told} (Rahul)"));
}

#[test]
fn only_words_that_the_user_cannot_read_need_it() {
    let shown = "To: Asha Sen\nSubject: Sunday lunch\nMessage body: Come at 5 PM.";
    assert_eq!(foreign(shown, "hi-IN").unwrap(), "Sunday lunch\nCome at 5 PM.");
    assert_eq!(foreign("Message: कल मिलते हैं", "bn-IN").unwrap(), "कल मिलते हैं");
    // The words before a colon can belong to the message.
    assert_eq!(foreign("Sunday: I am at home", "hi-IN").unwrap(), "Sunday: I am at home");
    for (shown, code) in [
        ("Message: कल 5 बजे मिलते हैं", "hi-IN"),
        ("Message: Come at 5", "en-IN"),
        ("Message: Come at 5", "auto"),
        ("Message: 98300 12345", "hi-IN"),
        ("Message: https://example.in/a", "hi-IN"),
        ("To: asha@example.in\nMessage body: (empty)", "hi-IN"),
        ("", "hi-IN"),
    ] {
        assert_eq!(foreign(shown, code), None, "{shown}");
    }
}
