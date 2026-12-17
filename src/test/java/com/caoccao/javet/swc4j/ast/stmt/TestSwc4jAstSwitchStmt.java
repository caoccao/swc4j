/*
 * Copyright (c) 2026. caoccao.com Sam Cao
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

package com.caoccao.javet.swc4j.ast.stmt;

import com.caoccao.javet.swc4j.ast.BaseTestSuiteSwc4jAst;
import com.caoccao.javet.swc4j.ast.enums.Swc4jAstType;
import com.caoccao.javet.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.javet.swc4j.ast.miscs.Swc4jAstSwitchCase;
import com.caoccao.javet.swc4j.ast.program.Swc4jAstScript;
import com.caoccao.javet.swc4j.enums.Swc4jSourceMapOption;
import com.caoccao.javet.swc4j.exceptions.Swc4jCoreException;
import com.caoccao.javet.swc4j.outputs.Swc4jParseOutput;
import com.caoccao.javet.swc4j.outputs.Swc4jTransformOutput;
import org.junit.jupiter.api.Test;
import static org.assertj.core.api.Assertions.assertThat;


public class TestSwc4jAstSwitchStmt extends BaseTestSuiteSwc4jAst {
    @Test
    public void testSwitch() throws Swc4jCoreException {
        String code = "switch (a) { case 1: break; default: }";
        Swc4jParseOutput output = swc4j.parse(code, jsScriptParseOptions);
        Swc4jAstScript script = output.getProgram().as(Swc4jAstScript.class);
        Swc4jAstSwitchStmt switchStmt = assertAst(
                script, script.getBody().get(0).as(Swc4jAstSwitchStmt.class), Swc4jAstType.SwitchStmt, 0, 38);
        assertThat(switchStmt.getBodyCtxt()).isEqualTo(0);
        Swc4jAstIdent ident = assertAst(
                switchStmt, switchStmt.getDiscriminant().as(Swc4jAstIdent.class), Swc4jAstType.Ident, 8, 9);
        assertThat(ident.getSym()).isEqualTo("a");
        assertThat(switchStmt.getCases().size()).isEqualTo(2);
        Swc4jAstSwitchCase switchCase = assertAst(
                switchStmt, switchStmt.getCases().get(0), Swc4jAstType.SwitchCase, 13, 27);
        assertThat(switchCase.getTest().isPresent()).isTrue();
        assertAst(
                switchCase, switchCase.getCons().get(0).as(Swc4jAstBreakStmt.class), Swc4jAstType.BreakStmt, 21, 27);
        switchCase = assertAst(
                switchStmt, switchStmt.getCases().get(1), Swc4jAstType.SwitchCase, 28, 36);
        assertThat(switchCase.getTest().isPresent()).isFalse();
        assertThat(switchCase.getCons()).isEmpty();
        assertSpan(code, script);
    }

    @Test
    public void testSwitchRoundTrip() throws Swc4jCoreException {
        String code = "switch (a) { case 1: break; default: }";
        String expectedCode = """
                switch(a){
                  case 1:
                    break;
                  default:
                }
                """;
        // The plugin host forces the AST to be converted to Java and back to Rust.
        Swc4jTransformOutput output = swc4j.transform(code, jsScriptTransformOptions
                .setMinify(false)
                .setSourceMap(Swc4jSourceMapOption.None)
                .setPluginHost(program -> true));
        assertThat(output.getCode()).isEqualTo(expectedCode);
    }
}
