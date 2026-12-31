/*
 * Copyright (c) 2023-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.sanitizer.tutorials;

import com.caoccao.swc4j.sanitizer.checkers.SanitizerModuleFunctionChecker;
import com.caoccao.swc4j.sanitizer.exceptions.SanitizerException;
import com.caoccao.swc4j.sanitizer.options.SanitizerOptions;

public class TutorialSanitizer04FunctionRestriction {
    public static void main(String[] args) throws SanitizerException {
        String codeString = "function myMain() {}";
        // Check the script with the default option.
        try {
            new SanitizerModuleFunctionChecker().check(codeString);
        } catch (SanitizerException e) {
            System.out.println("/******************************************************/");
            System.out.println(codeString + " // Invalid");
            System.out.println("/******************************************************/");
            System.out.println(e.getMessage());
        }

        // Create a new option with keyword import enabled.
        SanitizerOptions options = SanitizerOptions.Default.toClone();
        options.getReservedFunctionIdentifierSet().remove("main");
        options.getReservedFunctionIdentifierSet().add("myMain");
        options.seal();
        // Check the script with the new option.
        new SanitizerModuleFunctionChecker(options).check(codeString);
        System.out.println("/******************************************************/");
        System.out.println(codeString + " // Valid");
        System.out.println("/******************************************************/");
    }
}
