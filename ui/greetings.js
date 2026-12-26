// The giant words over an empty chat. They follow the festival, the day and the hour. Each greeting is one or two lines.

const EVERY_YEAR = {
  '1-1': [['Happy', 'New Year!'], 'Help me pick one goal for this year'],
  '1-26': [['Happy', 'Republic Day!'], 'Explain the Constitution in five lines'],
  '2-14': [['Dil', 'garden garden'], 'Write a sweet message, not too filmy'],
  '3-8': [["Happy", "Women's Day!"], "Write a Women's Day note for my mom"],
  '4-1': [['Aap toh', 'topper ho'], 'Think of a harmless prank for my friend'],
  '8-15': [['Jai', 'Hind!'], 'Tell me a small story about 15 August 1947'],
  '9-5': [["Happy", "Teachers' Day!"], 'Write a thank you note to my teacher'],
  '10-2': [['Happy', 'Gandhi Jayanti'], 'Tell me something about Gandhi that few people know'],
  '11-14': [["Happy", "Children's Day!"], 'Tell me a bedtime story with a parrot in it'],
  '12-24': [['Santa', 'aa raha hai'], 'Give me last minute gift ideas under ₹500'],
  '12-25': [['Merry', 'Christmas!'], 'Write a Christmas wish for the family group'],
  '12-31': [['Bye bye,', '%Y!'], 'Write a funny goodbye to this year'],
};

// These move with the moon, so each year needs its own dates. They are for most of India: some states are a day earlier or later.
const ONE_YEAR = {
  '2027-1-14': [['Happy', 'Sankranti!'], 'Give me an easy recipe for til laddoo'],
  '2027-1-15': [['Happy', 'Pongal!'], 'Give me an easy recipe for sweet Pongal'],
  '2027-3-10': [['Eid', 'Mubarak!'], 'Write an Eid wish in Urdu and English'],
  '2027-3-22': [['Holi', 'hai!'], 'How do I get Holi colour out of my hair?'],
  '2027-3-23': [['Holi', 'hai!'], 'How do I get Holi colour out of my hair?'],
  '2027-4-7': [['Naya saal', 'mubarak!'], 'What do people eat on Ugadi, and why?'],
  '2027-5-17': [['Eid', 'Mubarak!'], 'Write an Eid wish in Urdu and English'],
  '2027-8-17': [['Happy', 'Rakhi!'], 'Rakhi gift ideas for my sister under ₹1,000'],
  '2027-8-25': [['Happy', 'Janmashtami!'], 'Tell me a short story about little Krishna'],
  '2027-9-4': [['Ganpati Bappa', 'Morya!'], 'Give me an easy recipe for modak'],
  '2027-9-12': [['Happy', 'Onam!'], 'List the dishes of an Onam sadya'],
  '2027-9-30': [['Garba', 'karein?'], 'Teach me one simple garba step'],
  '2027-10-9': [['Happy', 'Dussehra!'], 'Write a Dussehra wish for my office group'],
  '2027-10-28': [['Diwali', 'aa gayi!'], 'Make a plan to clean my room in one hour'],
  '2027-10-29': [['Happy', 'Diwali!'], 'Write a Diwali wish that is not a copy'],
};

// From this hour on.
const HOURS = [
  [0, [['Abhi tak', 'jaag rahe ho?'], ['So jao', 'yaar'], ['Neend', 'nahi aayi?']]],
  [5, [['Good', 'morning ji'], ['Chai', 'pi li?'], ['Itni', 'subah subah?']]],
  [9, [['Kya', 'haal hai?'], ['Aur batao,', 'kya plan?'], ['Chalo,', 'shuru karein']]],
  [12, [['Khaana', 'khaya?'], ['Lunch mein', 'kya hai?'], ['Kya', 'haal hai?']]],
  [15, [['Chai', 'break?'], ['Kya chal', 'raha hai?'], ['Neend', 'aa rahi hai?']]],
  [18, [['Kaisa', 'raha din?'], ['Kya', 'scene hai?'], ['Aur', 'sunao']]],
  [21, [['Kya', 'scene hai?'], ['Dinner', 'ho gaya?'], ['Bas ek', 'aur kaam?']]],
];
// These take the place of the normal ones in one part of a week.
const MOODS = [
  { day: 1, from: 5, to: 12, lines: [['Monday', 'hai, sorry'], ['Uth jao,', 'Monday hai']] },
  { day: 5, from: 17, to: 24, lines: [['Weekend', 'aa gaya!'], ['Friday', 'hai boss']] },
  { day: 0, from: 5, to: 12, lines: [['Aaj toh', 'Sunday hai'], ['Itni jaldi?', 'Sunday hai']] },
  { day: 0, from: 19, to: 24, lines: [['Kal phir', 'Monday'], ['Sunday', 'khatam?']] },
];
// Somebody who speaks another language gets its own hello.
export const HELLO = { bn: 'নমস্কার!', ta: 'வணக்கம்!', te: 'నమస్కారం!', mr: 'नमस्कार!', gu: 'નમસ્તે!', kn: 'ನಮಸ್ಕಾರ!', ml: 'നമസ്കാരം!', pa: 'ਸਤ ਸ੍ਰੀ ਅਕਾਲ!', or: 'ନମସ୍କାର!', ur: 'آداب!' };

/** `random` is a number from 0 up to 1. The answer has `lines`, and an `idea` for a question on a special day. */
export function greeting(now = new Date(), language = 'auto', random = Math.random()) {
  const [day, hour, date] = [now.getDay(), now.getHours(), `${now.getMonth() + 1}-${now.getDate()}`];
  const event = ONE_YEAR[`${now.getFullYear()}-${date}`] ?? EVERY_YEAR[date];
  if (event) {
    const [lines, idea] = event;
    return { lines: lines.map((line) => line.replace('%Y', now.getFullYear())), idea };
  }
  const hello = HELLO[language.split('-')[0]];
  if (hello) return { lines: [hello] };
  const mood = MOODS.find((m) => m.day === day && hour >= m.from && hour < m.to);
  const list = mood?.lines ?? HOURS.findLast(([from]) => hour >= from)[1];
  return { lines: list[Math.floor(random * list.length)] };
}
