# Third-party code

What Dupla takes from other projects, apart from the packages in `Cargo.lock` and `yarn.lock`.

## T3 Code

<https://github.com/pingdotgg/t3code>, at commit `1b7699d` (December 23, 2026).

The design of the chat (messages, work log, questions, approvals and message box) and its colors, how the message box takes files and what it does with each paste, the names and descriptions of the browser tools, part of the assistants' instructions, the way of installing the assistants' programs and signing in to them, and part of the Spanish texts are adapted from T3 Code. Dupla is an independent project: T3 Tools, Inc. doesn't make, endorse or maintain it. "T3 Code" is its trademark, and nothing here uses its name, logo or icons as its own.

```text
MIT License

Copyright (c) 2026 T3 Tools Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Playwright

<https://github.com/microsoft/playwright>, `playwright-core` 1.64.1. `crates/core/page/playwright-injected.js` is the script it runs inside pages, extracted from its bundle without changes. Apache License 2.0, the same as [this project's](LICENSE).

```text
Playwright
Copyright (c) Microsoft Corporation

This software contains code derived from the Puppeteer project (https://github.com/puppeteer/puppeteer),
available under the Apache 2.0 license (https://github.com/puppeteer/puppeteer/blob/master/LICENSE).
```
