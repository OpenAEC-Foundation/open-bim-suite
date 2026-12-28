// The last line printed is shown in the status bar; an exit status other than 0 shows the last
// line of the error output as an error.
import { suite } from "./suite.mjs";

const window = await suite();
try {
  const nl = window.language === "nl";
  if (process.argv[2] === "by-level") {
    const { groups } = await window.run("element.find", { group_by: "level" });
    const told = Object.entries(groups).map(([level, count]) => `${level}: ${count}`);
    console.log(told.join(", ") || (nl ? "geen elementen" : "no elements"));
  } else {
    const { total } = await window.run("element.find", { limit: 1 });
    console.log(nl ? `${total} elementen` : `${total} elements`);
  }
} catch (why) {
  console.error(why.message);
  process.exitCode = 1;
} finally {
  window.close();
}
