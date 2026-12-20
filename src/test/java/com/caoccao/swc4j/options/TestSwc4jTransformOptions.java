/*
 * Copyright (c) 2024-2026. caoccao.com Sam Cao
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

package com.caoccao.swc4j.options;

import com.caoccao.swc4j.BaseTestSuite;
import com.caoccao.swc4j.enums.Swc4jMediaType;
import com.caoccao.swc4j.enums.Swc4jParseMode;
import com.caoccao.swc4j.enums.Swc4jSourceMapOption;
import com.caoccao.swc4j.exceptions.Swc4jCoreException;
import com.caoccao.swc4j.outputs.Swc4jTransformOutput;
import org.junit.jupiter.api.Test;
import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;


public class TestSwc4jTransformOptions extends BaseTestSuite {

    @Test
    public void testJsxWithDefaultOptions() throws Swc4jCoreException {
        String code = """
                import React from 'react';
                import './App.css';
                function App() {
                    return (
                        <h1> Hello World! </h1>
                    );
                }
                export default App;""";
        String expectedCode = "import React from\"react\";import\"./App.css\";function App(){return(<h1> Hello World! </h1>);}export default App;\n";
        String expectedSourceMapPrefix = "//# sourceMappingURL=data:application/json;base64,";
        Swc4jTransformOutput output = swc4j.transform(code, jsxModuleTransformOptions);
        assertThat(output).isNotNull();
        assertThat(output.getParseMode()).isEqualTo(Swc4jParseMode.Module);
        assertThat(output.getMediaType()).isEqualTo(Swc4jMediaType.Jsx);
        assertThat(output.getCode().substring(0, expectedCode.length())).isEqualTo(expectedCode);
        assertThat(
                output.getCode().substring(
                        expectedCode.length(),
                        expectedCode.length() + expectedSourceMapPrefix.length())
        ).isEqualTo(
                expectedSourceMapPrefix
        );;
    }

    @Test
    public void testOmitLastSemi() throws Swc4jCoreException {
        var options = new Swc4jTransformOptions().setMinify(true).setOmitLastSemi(true).setSourceMap(Swc4jSourceMapOption.None);
        for (String code : new String[]{"while (ready);", "if (a);", "for (;;);", "if (a) {} else;"}) {
            String output = swc4j.transform(code, options).getCode();
            assertThat(output).endsWith(";");
            swc4j.parse(output, jsScriptParseOptions);
        }
        assertThat(swc4j.transform("f();", options).getCode()).isEqualTo("f()");
    }

    @Test
    public void testTypeScriptWithDefaultOptions() throws Swc4jCoreException {
        String code = "function add(a:number, b:number) { return a+b; }";
        String expectedCode = "function add(a:number,b:number){return a+b;}\n";
        String expectedSourceMapPrefix = "//# sourceMappingURL=data:application/json;base64,";
        Swc4jTransformOutput output = swc4j.transform(code, tsModuleTransformOptions);
        assertThat(output).isNotNull();
        assertThat(output.getParseMode()).isEqualTo(Swc4jParseMode.Module);
        assertThat(output.getMediaType()).isEqualTo(Swc4jMediaType.TypeScript);
        assertThat(output.getCode().substring(0, expectedCode.length())).isEqualTo(expectedCode);
        assertThat(
                output.getCode().substring(
                        expectedCode.length(),
                        expectedCode.length() + expectedSourceMapPrefix.length())
        ).isEqualTo(
                expectedSourceMapPrefix
        );;
    }

    @Test
    public void testTypeScriptWithoutMinifyAndSourceMap() throws Swc4jCoreException {
        String code = "function add(a:number, b:number) { return a+b; }";
        String expectedCode = """
                function add(a: number, b: number) {
                  return a + b;
                }
                """;
        Swc4jTransformOutput output = swc4j.transform(code, tsModuleTransformOptions
                .setMinify(false)
                .setSourceMap(Swc4jSourceMapOption.None));
        assertThat(output).isNotNull();
        assertThat(output.getParseMode()).isEqualTo(Swc4jParseMode.Module);
        assertThat(output.getMediaType()).isEqualTo(Swc4jMediaType.TypeScript);
        assertThat(output.getCode()).isEqualTo(expectedCode);
        assertThat(output.getSourceMap()).isNull();
    }

    @Test
    public void testTypeScriptWithoutMinifyWithSeparateSourceMap() throws Swc4jCoreException {
        String code = "function add(a:number, b:number) { return a+b; }";
        String expectedCode = """
                function add(a: number, b: number) {
                  return a + b;
                }
                """;
        Swc4jTransformOutput output = swc4j.transform(code, tsModuleTransformOptions
                .setMinify(false)
                .setSourceMap(Swc4jSourceMapOption.Separate));
        assertThat(output).isNotNull();
        assertThat(output.getParseMode()).isEqualTo(Swc4jParseMode.Module);
        assertThat(output.getMediaType()).isEqualTo(Swc4jMediaType.TypeScript);
        assertThat(output.getCode()).isEqualTo(expectedCode);
        assertThat(output.getSourceMap()).isNotNull();
    }

    @Test
    public void testWrongMediaType() {
        String code = "function add(a:number, b:number) { return a+b; }";
        assertThatThrownBy(() -> swc4j.transform(code, jsModuleTransformOptions))
                .isInstanceOf(Swc4jCoreException.class)
                .hasMessageContaining("Expected ','")
                .hasMessageContaining("file:///main.js:1:15")
                .hasMessageContaining("function add(a:number, b:number) { return a+b; }");
    }
}
