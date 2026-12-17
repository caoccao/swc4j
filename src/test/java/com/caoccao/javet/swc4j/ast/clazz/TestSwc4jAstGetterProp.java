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

package com.caoccao.javet.swc4j.ast.clazz;

import com.caoccao.javet.swc4j.ast.BaseTestSuiteSwc4jAst;
import com.caoccao.javet.swc4j.ast.enums.Swc4jAstType;
import com.caoccao.javet.swc4j.ast.expr.Swc4jAstIdentName;
import com.caoccao.javet.swc4j.ast.expr.Swc4jAstParenExpr;
import com.caoccao.javet.swc4j.ast.expr.lit.Swc4jAstObjectLit;
import com.caoccao.javet.swc4j.ast.program.Swc4jAstScript;
import com.caoccao.javet.swc4j.ast.stmt.Swc4jAstExprStmt;
import com.caoccao.javet.swc4j.ast.stmt.Swc4jAstReturnStmt;
import com.caoccao.javet.swc4j.enums.Swc4jSourceMapOption;
import com.caoccao.javet.swc4j.exceptions.Swc4jCoreException;
import com.caoccao.javet.swc4j.outputs.Swc4jParseOutput;
import com.caoccao.javet.swc4j.outputs.Swc4jTransformOutput;
import org.junit.jupiter.api.Test;
import static org.assertj.core.api.Assertions.assertThat;


public class TestSwc4jAstGetterProp extends BaseTestSuiteSwc4jAst {
    @Test
    public void testGetter() throws Swc4jCoreException {
        String code = "({ get a(): number { return 1; } })";
        Swc4jParseOutput output = swc4j.parse(code, tsScriptParseOptions);
        Swc4jAstScript script = output.getProgram().as(Swc4jAstScript.class);
        Swc4jAstExprStmt exprStmt = assertAst(
                script, script.getBody().get(0).as(Swc4jAstExprStmt.class), Swc4jAstType.ExprStmt, 0, 35);
        Swc4jAstParenExpr parenExpr = assertAst(
                exprStmt, exprStmt.getExpr().as(Swc4jAstParenExpr.class), Swc4jAstType.ParenExpr, 0, 35);
        Swc4jAstObjectLit objectLit = assertAst(
                parenExpr, parenExpr.getExpr().as(Swc4jAstObjectLit.class), Swc4jAstType.ObjectLit, 1, 34);
        Swc4jAstGetterProp getterProp = assertAst(
                objectLit, objectLit.getProps().get(0).as(Swc4jAstGetterProp.class), Swc4jAstType.GetterProp, 3, 32);
        Swc4jAstIdentName identName = assertAst(
                getterProp, getterProp.getKey().as(Swc4jAstIdentName.class), Swc4jAstType.IdentName, 7, 8);
        assertThat(identName.getSym()).isEqualTo("a");
        Swc4jAstFunction function = assertAst(
                getterProp, getterProp.getFunction(), Swc4jAstType.Function, 3, 32);
        assertThat(function.getThisParam().isPresent()).isFalse();
        assertThat(function.getParams()).isEmpty();
        assertThat(function.getReturnType().isPresent()).isTrue();
        assertAst(function, function.getReturnType().get(), Swc4jAstType.TsTypeAnn, 10, 18);
        assertThat(function.getBody().isPresent()).isTrue();
        Swc4jAstFunctionBody functionBody = assertAst(
                function, function.getBody().get(), Swc4jAstType.FunctionBody, 19, 32);
        assertThat(functionBody.getStmts().size()).isEqualTo(1);
        assertAst(
                functionBody, functionBody.getStmts().get(0).as(Swc4jAstReturnStmt.class), Swc4jAstType.ReturnStmt, 21, 30);
        assertSpan(code, script);
    }

    @Test
    public void testGetterRoundTrip() throws Swc4jCoreException {
        String code = "({ get a(): number { return 1; } })";
        String expectedCode = """
                ({
                  get a (): number {
                    return 1;
                  }
                });
                """;
        // The plugin host forces the AST to be converted to Java and back to Rust.
        Swc4jTransformOutput output = swc4j.transform(code, tsScriptTransformOptions
                .setMinify(false)
                .setSourceMap(Swc4jSourceMapOption.None)
                .setPluginHost(program -> true));
        assertThat(output.getCode()).isEqualTo(expectedCode);
    }
}
