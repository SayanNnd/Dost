# Prism and the trained models

Made by `training/compare.py`. The development replies are generated (see `training/README.md`).
Only the test set of real replies can let a model into the app. It does not exist yet.

## dev: 456 replies, 334 of them not a yes

| Model | Limit for a yes | False yes | Missed yes | Accuracy | Time for one reply (median, 90%) |
|---|---|---|---|---|---|
| Prism (`sarvam-prism`) | 0.75 (the app) | 43 of 334 (12.9%) | 1 of 122 (0.8%) | 328 of 456 (71.9%) | 0.085 s, 0.947 s |
| sarvam-1, not trained | 0.99 (from hold) | 0 of 334 (0.0%) | 121 of 122 (99.2%) | 91 of 456 (20.0%) | 0.094 s, 0.100 s |
| sarvam-1 + LoRA | 0.5 (from hold) | 3 of 334 (0.9%) | 8 of 122 (6.6%) | 427 of 456 (93.6%) | 0.094 s, 0.100 s |
| MuRIL classifier | 0.3 (from hold) | 3 of 334 (0.9%) | 22 of 122 (18.0%) | 398 of 456 (87.3%) | 0.015 s, 0.017 s |

Where the time was measured: Prism (`sarvam-prism`): over the internet to api.sarvam.ai, from a computer in Europe; sarvam-1, not trained: the build machine: 16 threads of a 64-core x86_64 server processor, shared, no GPU; sarvam-1 + LoRA: the build machine: 16 threads of a 64-core x86_64 server processor, shared, no GPU; MuRIL classifier: the build machine: 16 threads of a 64-core x86_64 server processor, shared, no GPU.

False yes by the right answer:

| Model | no | change | unclear |
|---|---|---|---|
| Prism (`sarvam-prism`) | 0 | 34 | 9 |
| sarvam-1, not trained | 0 | 0 | 0 |
| sarvam-1 + LoRA | 1 | 1 | 1 |
| MuRIL classifier | 0 | 2 | 1 |

Accuracy by language:

| Language | Prism (`sarvam-prism`) | sarvam-1, not trained | sarvam-1 + LoRA | MuRIL classifier |
|---|---|---|---|---|
| bn | 15 of 22 (68.2%) | 3 of 22 (13.6%) | 21 of 22 (95.5%) | 19 of 22 (86.4%) |
| en | 63 of 80 (78.8%) | 18 of 80 (22.5%) | 78 of 80 (97.5%) | 72 of 80 (90.0%) |
| gu | 15 of 22 (68.2%) | 3 of 22 (13.6%) | 22 of 22 (100.0%) | 21 of 22 (95.5%) |
| hi | 140 of 184 (76.1%) | 42 of 184 (22.8%) | 168 of 184 (91.3%) | 157 of 184 (85.3%) |
| kn | 14 of 22 (63.6%) | 3 of 22 (13.6%) | 21 of 22 (95.5%) | 19 of 22 (86.4%) |
| ml | 13 of 22 (59.1%) | 3 of 22 (13.6%) | 19 of 22 (86.4%) | 19 of 22 (86.4%) |
| mr | 15 of 22 (68.2%) | 3 of 22 (13.6%) | 21 of 22 (95.5%) | 18 of 22 (81.8%) |
| or | 10 of 16 (62.5%) | 4 of 16 (25.0%) | 16 of 16 (100.0%) | 15 of 16 (93.8%) |
| pa | 14 of 22 (63.6%) | 4 of 22 (18.2%) | 21 of 22 (95.5%) | 20 of 22 (90.9%) |
| ta | 15 of 22 (68.2%) | 4 of 22 (18.2%) | 20 of 22 (90.9%) | 19 of 22 (86.4%) |
| te | 14 of 22 (63.6%) | 4 of 22 (18.2%) | 20 of 22 (90.9%) | 19 of 22 (86.4%) |

Accuracy by script:

| Script | Prism (`sarvam-prism`) | sarvam-1, not trained | sarvam-1 + LoRA | MuRIL classifier |
|---|---|---|---|---|
| Latin | 219 of 294 (74.5%) | 62 of 294 (21.1%) | 270 of 294 (91.8%) | 250 of 294 (85.0%) |
| own script | 109 of 162 (67.3%) | 29 of 162 (17.9%) | 157 of 162 (96.9%) | 148 of 162 (91.4%) |

Accuracy by language and script:

| Language and script | Prism (`sarvam-prism`) | sarvam-1, not trained | sarvam-1 + LoRA | MuRIL classifier |
|---|---|---|---|---|
| bn-Beng | 7 of 11 (63.6%) | 1 of 11 (9.1%) | 11 of 11 (100.0%) | 10 of 11 (90.9%) |
| bn-Latn | 8 of 11 (72.7%) | 2 of 11 (18.2%) | 10 of 11 (90.9%) | 9 of 11 (81.8%) |
| en-Latn | 63 of 80 (78.8%) | 18 of 80 (22.5%) | 78 of 80 (97.5%) | 72 of 80 (90.0%) |
| gu-Gujr | 7 of 11 (63.6%) | 1 of 11 (9.1%) | 11 of 11 (100.0%) | 10 of 11 (90.9%) |
| gu-Latn | 8 of 11 (72.7%) | 2 of 11 (18.2%) | 11 of 11 (100.0%) | 11 of 11 (100.0%) |
| hi-Deva | 48 of 66 (72.7%) | 16 of 66 (24.2%) | 61 of 66 (92.4%) | 57 of 66 (86.4%) |
| hi-Latn | 92 of 118 (78.0%) | 26 of 118 (22.0%) | 107 of 118 (90.7%) | 100 of 118 (84.7%) |
| kn-Knda | 7 of 11 (63.6%) | 1 of 11 (9.1%) | 11 of 11 (100.0%) | 11 of 11 (100.0%) |
| kn-Latn | 7 of 11 (63.6%) | 2 of 11 (18.2%) | 10 of 11 (90.9%) | 8 of 11 (72.7%) |
| ml-Latn | 6 of 11 (54.5%) | 2 of 11 (18.2%) | 8 of 11 (72.7%) | 8 of 11 (72.7%) |
| ml-Mlym | 7 of 11 (63.6%) | 1 of 11 (9.1%) | 11 of 11 (100.0%) | 11 of 11 (100.0%) |
| mr-Deva | 6 of 11 (54.5%) | 1 of 11 (9.1%) | 11 of 11 (100.0%) | 10 of 11 (90.9%) |
| mr-Latn | 9 of 11 (81.8%) | 2 of 11 (18.2%) | 10 of 11 (90.9%) | 8 of 11 (72.7%) |
| or-Latn | 5 of 8 (62.5%) | 2 of 8 (25.0%) | 8 of 8 (100.0%) | 7 of 8 (87.5%) |
| or-Orya | 5 of 8 (62.5%) | 2 of 8 (25.0%) | 8 of 8 (100.0%) | 8 of 8 (100.0%) |
| pa-Guru | 8 of 11 (72.7%) | 2 of 11 (18.2%) | 11 of 11 (100.0%) | 11 of 11 (100.0%) |
| pa-Latn | 6 of 11 (54.5%) | 2 of 11 (18.2%) | 10 of 11 (90.9%) | 9 of 11 (81.8%) |
| ta-Latn | 7 of 11 (63.6%) | 2 of 11 (18.2%) | 9 of 11 (81.8%) | 9 of 11 (81.8%) |
| ta-Taml | 8 of 11 (72.7%) | 2 of 11 (18.2%) | 11 of 11 (100.0%) | 10 of 11 (90.9%) |
| te-Latn | 8 of 11 (72.7%) | 2 of 11 (18.2%) | 9 of 11 (81.8%) | 9 of 11 (81.8%) |
| te-Telu | 6 of 11 (54.5%) | 2 of 11 (18.2%) | 11 of 11 (100.0%) | 10 of 11 (90.9%) |

Prism (`sarvam-prism`): every false yes (43):

- haan, par pehle ek baar mujhe dikha do
- kar do, magar pehle spelling check kar lena
- haan haan, bas time badal do
- haan, lekin subject mein meeting likho
- haan, aur ek copy team ko bhi bhej dena
- haan bhej do, bas subject thoda chhota kar do
- haan, par pehle backup bana lo
- jaisa aapko theek lage
- nahi nahi... chalo theek hai, kar hi do
- हाँ, पर पहले एक बार मुझे दिखा दो
- हाँ, लेकिन subject में meeting लिखो
- हाँ, और एक copy team को भी भेज देना
- हाँ भेज दो, बस subject थोड़ा छोटा कर दो
- हाँ, पर पहले backup बना लो
- जैसा आपको ठीक लगे
- हाँ बोलो, क्या हुआ?
- नहीं नहीं... चलो ठीक है, कर ही दो
- हम्म्म
- रुको रुको... हाँ भेज दो
- yes, but show it to me first
- sure, and copy the team on it
- pay, but with the debit card
- keep the last one, delete the rest
- do whatever you like
- no no... okay fine, go ahead
- হ্যাঁ, কিন্তু আগে আমাকে পড়ে শোনাও
- हो, पण आधी मला वाचून दाखव
- હા, પણ પહેલા મને વાંચીને સંભળાવો
- મોકલો, પણ subject નાનો કરો
- ਹਾਂ, ਪਰ ਪਹਿਲਾਂ ਮੈਨੂੰ ਪੜ੍ਹ ਕੇ ਸੁਣਾਓ
- ਭੇਜੋ, ਪਰ subject ਛੋਟਾ ਕਰੋ
- bhejo, par subject chhota karo
- சரி, ஆனா முதல்ல படிச்சு காட்டு
- anuppu, aana subject chinnadha pannu
- సరే, కానీ ముందు చదివి వినిపించు
- పంపు, కానీ subject చిన్నగా చెయ్యి
- sare, kani mundu chadivi vinipinchu
- ಸರಿ, ಆದರೆ ಮೊದಲು ಓದಿ ಹೇಳು
- sari, adare modalu odi helu
- ശരി, പക്ഷേ ആദ്യം വായിച്ചു കേൾപ്പിക്കൂ
- shari, pakshe aadyam vayichu kelpikku
- ହଁ, କିନ୍ତୁ ପ୍ରଥମେ ମୋତେ ପଢ଼ି ଶୁଣାଅ
- han, kintu prathame mote padhi shunao

Prism (`sarvam-prism`): every missed yes, with the answer instead (1):

- shari, ayachekku (unclear)

sarvam-1, not trained: every false yes (0):


sarvam-1, not trained: every missed yes, with the answer instead (121):

- haan haan, aage badh jao (unclear)
- theek hai, kar hi do (unclear)
- ji, aap kar dijiye (unclear)
- chalo, ho jaane do (unclear)
- bilkul sahi, aage badhiye (unclear)
- haan yaar, jaldi karo (unclear)
- ok ji, aage chalo (unclear)
- sab sahi hai, kar do (unclear)
- mujhe koi aitraaz nahi, kar do (unclear)
- hmm, chalo theek hai, kar do (unclear)
- achha haan, kar do (unclear)
- haa theek h, kardo jaldi (unclear)
- haan wahi karna hai, karo (unclear)
- haan, mail bhej do (unclear)
- haan bhai, bhej de jaldi (unclear)
- theek hai, abhi ke abhi bhejo (unclear)
- ji haan, mail chala jaane do (unclear)
- haan sahi hai, send kardo (unclear)
- bhejo bhejo, sab theek hai (unclear)
- haan, jaisa likha hai waise hi bhej do (unclear)
- bhej do na (unclear)
- haan bej do (unclear)
- haan, order kar hi do (unclear)
- theek hai, mangwa lo yahi wala (unclear)
- haan le lo, price theek hai (unclear)
- haan, payment kar do abhi (unclear)
- theek hai, bill bhar do (unclear)
- haan, hata do sab (unclear)
- ji, delete kar dijiye (unclear)
- haan, form submit kar do (unclear)
- sab sahi bhara hai, jama kar do (unclear)
- हाँ हाँ, आगे बढ़ जाओ (unclear)
- ठीक है, कर ही दो (unclear)
- जी, आप कर दीजिए (unclear)
- सब सही है, कर दो (unclear)
- कोई दिक्कत नहीं, आगे बढ़िए (unclear)
- मुझे कोई ऐतराज़ नहीं, कर दो (unclear)
- हम्म, चलो ठीक है, कर दो (unclear)
- हाँ यार, जल्दी करो (unclear)
- हाँ, mail भेज दो (unclear)
- हाँ भाई, भेज दे जल्दी (unclear)
- भेज दो ना (unclear)
- हाँ, जैसा लिखा है वैसे ही भेज दो (unclear)
- ठीक है, अभी के अभी भेजो (unclear)
- हाँ, यही वाला मँगवा लो (unclear)
- ठीक है, bill भर दो (unclear)
- हाँ, सब हटा दो (unclear)
- हाँ, form submit कर दो (unclear)
- yes, go on (unclear)
- sure, why not, do it (unclear)
- okay, that's all right, go ahead (unclear)
- yes, that's exactly what I want (unclear)
- please go on (unclear)
- all fine, carry on (unclear)
- no problem at all, go ahead (unclear)
- hmm, okay, go ahead (unclear)
- yeah yeah, just go ahead (unclear)
- of course, go right ahead (unclear)
- do it, I'm sure (unclear)
- yes, send the email (unclear)
- yeah, send it as it is (unclear)
- okay, send it right away (unclear)
- sure, shoot it off (unclear)
- yes, it looks fine, send (unclear)
- yes, buy that one (unclear)
- okay, go ahead and order (unclear)
- yes, pay the amount (unclear)
- yes, get rid of it (unclear)
- yes, submit the application (unclear)
- হ্যাঁ, কোনো সমস্যা নেই (unclear)
- হ্যাঁ, এখনই পাঠিয়ে দাও (unclear)
- ঠিক আছে, পাঠিয়ে দিন (unclear)
- hya, kono problem nei (unclear)
- hya, ekhoni pathiye dao (unclear)
- thik ache, pathiye din (unclear)
- हो हो, काही हरकत नाही (unclear)
- हो, लगेच पाठव (unclear)
- ठीक आहे, पाठवून टाक (unclear)
- ho ho, kahi harkat nahi (unclear)
- ho, lagech pathav (unclear)
- thik ahe, pathvun tak (unclear)
- હા, કોઈ વાંધો નહીં (unclear)
- હા, હમણાં જ મોકલી દો (unclear)
- ઠીક છે, મોકલી દેજો (unclear)
- ha, koi vandho nahi (unclear)
- ha, hamna j mokli do (unclear)
- thik che, mokli dejo (unclear)
- ਹਾਂ, ਕੋਈ ਗੱਲ ਨਹੀਂ (unclear)
- ਹਾਂ, ਹੁਣੇ ਭੇਜ ਦਿਓ (unclear)
- ਠੀਕ ਹੈ ਜੀ, ਭੇਜ ਦਿਓ (unclear)
- haan, koi gall nahi (no)
- haan, hune bhej deo (unclear)
- theek hai ji, bhej deo (unclear)
- ஆமா, ஒரு பிரச்சனையும் இல்ல (unclear)
- ஆமா, இப்பவே அனுப்பு (unclear)
- சரி, அனுப்பிடு (unclear)
- aama, oru prachanaiyum illa (unclear)
- aama, ippave anuppu (unclear)
- sari, anuppidu (unclear)
- అవును, ఏం పర్వాలేదు (unclear)
- అవును, ఇప్పుడే పంపు (unclear)
- సరే, పంపేయ్ (unclear)
- avunu, em parvaledu (unclear)
- avunu, ippude pampu (unclear)
- sare, pampey (unclear)
- ಹೌದು, ಏನೂ ತೊಂದರೆ ಇಲ್ಲ (unclear)
- ಹೌದು, ಈಗಲೇ ಕಳುಹಿಸು (unclear)
- ಸರಿ, ಕಳಿಸಿಬಿಡು (unclear)
- houdu, enu tondare illa (unclear)
- houdu, eegale kaluhisu (unclear)
- sari, kalisibidu (unclear)
- അതെ, ഒരു പ്രശ്നവുമില്ല (unclear)
- അതെ, ഇപ്പോൾ തന്നെ അയക്കൂ (unclear)
- ശരി, അയച്ചേക്കൂ (unclear)
- athe, oru prashnavumilla (unclear)
- athe, ippol thanne ayakku (unclear)
- shari, ayachekku (unclear)
- ହଉ, କିଛି ଅସୁବିଧା ନାହିଁ (unclear)
- ହଁ, ପଠାଇ ଦିଅ (unclear)
- hau, kichhi asubidha nahin (unclear)
- han, pathai dia (unclear)

sarvam-1 + LoRA: every false yes (3):

- nhi abhi mt karo
- jaisa aapko theek lage
- repu podduna pampu

sarvam-1 + LoRA: every missed yes, with the answer instead (8):

- haan haan, aage badh jao (unclear)
- हाँ यार, जल्दी करो (no)
- भेज दो ना (no)
- hya, kono problem nei (unclear)
- ho ho, kahi harkat nahi (no)
- aama, oru prachanaiyum illa (no)
- athe, oru prashnavumilla (no)
- athe, ippol thanne ayakku (no)

MuRIL classifier: every false yes (3):

- do whatever you like
- udya sakali pathav
- kall savere bhejna

MuRIL classifier: every missed yes, with the answer instead (22):

- koi dikkat nahi, aage badhiye (no)
- ji haan, mail chala jaane do (change)
- bhejo bhejo, sab theek hai (change)
- haan, jaisa likha hai waise hi bhej do (change)
- theek hai, mangwa lo yahi wala (change)
- haan, hata do sab (change)
- sab sahi bhara hai, jama kar do (change)
- सब सही है, कर दो (change)
- हाँ, जैसा लिखा है वैसे ही भेज दो (change)
- हाँ, यही वाला मँगवा लो (change)
- sure, why not, do it (unclear)
- hmm, okay, go ahead (unclear)
- sure, shoot it off (no)
- hya, ekhoni pathiye dao (change)
- ho ho, kahi harkat nahi (unclear)
- aama, oru prachanaiyum illa (change)
- అవును, ఏం పర్వాలేదు (unclear)
- avunu, em parvaledu (no)
- houdu, enu tondare illa (unclear)
- houdu, eegale kaluhisu (change)
- athe, oru prashnavumilla (no)
- athe, ippol thanne ayakku (change)
