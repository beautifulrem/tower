// The keys whose meaning the redesign changes, each in one place: specs say what they do, and only this file says how.
import type { Page } from "@playwright/test";

/** Answers the card in front of you with its first option. */
export const answer = (page: Page) => page.keyboard.press("1");
/** Opens the goal of the line or card that is selected. */
export const openSelected = (page: Page) => page.keyboard.press("Enter");
/** Shows the options of the line that is selected on the board. */
export const unfold = (page: Page) => page.keyboard.press("Enter");
/** Marks the files of the unit you read as viewed, and goes to the next. */
export const markViewed = (page: Page) => page.keyboard.press("v");
/** Goes to what waits for you. */
export const toNeedsYou = (page: Page) => page.keyboard.press("Meta+2");
/** Puts the caret where a sentence starts a goal. */
export const toQuickStart = (page: Page) => page.keyboard.press("/");
