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
import com.caoccao.javet.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.javet.swc4j.ast.program.Swc4jAstScript;
import com.caoccao.javet.swc4j.ast.stmt.Swc4jAstExprStmt;
import com.caoccao.javet.swc4j.enums.Swc4jSourceMapOption;
import com.caoccao.javet.swc4j.exceptions.Swc4jCoreException;
import com.caoccao.javet.swc4j.outputs.Swc4jParseOutput;
import com.caoccao.javet.swc4j.outputs.Swc4jTransformOutput;
import org.junit.jupiter.api.Test;
import static org.assertj.core.api.Assertions.assertThat;


public class TestSwc4jAstSetterProp extends BaseTestSuiteSwc4jAst {
    @Test
    public void testSetter() throws Swc4jCoreException {
        String code = "({ set a(v: number) {} })";
        Swc4jParseOutput output = swc4j.parse(code, tsScriptParseOptions);
        Swc4jAstScript script = output.getProgram().as(Swc4jAstScript.class);
        Swc4jAstExprStmt exprStmt = assertAst(
                script, script.getBody().get(0).as(Swc4jAstExprStmt.class), Swc4jAstType.ExprStmt, 0, 25);
        Swc4jAstParenExpr parenExpr = assertAst(
                exprStmt, exprStmt.getExpr().as(Swc4jAstParenExpr.class), Swc4jAstType.ParenExpr, 0, 25);
        Swc4jAstObjectLit objectLit = assertAst(
                parenExpr, parenExpr.getExpr().as(Swc4jAstObjectLit.class), Swc4jAstType.ObjectLit, 1, 24);
        Swc4jAstSetterProp setterProp = assertAst(
                objectLit, objectLit.getProps().get(0).as(Swc4jAstSetterProp.class), Swc4jAstType.SetterProp, 3, 22);
        Swc4jAstIdentName identName = assertAst(
                setterProp, setterProp.getKey().as(Swc4jAstIdentName.class), Swc4jAstType.IdentName, 7, 8);
        assertThat(identName.getSym()).isEqualTo("a");
        Swc4jAstFunction function = assertAst(
                setterProp, setterProp.getFunction(), Swc4jAstType.Function, 3, 22);
        assertThat(function.getThisParam().isPresent()).isFalse();
        assertThat(function.getReturnType().isPresent()).isFalse();
        assertThat(function.getParams().size()).isEqualTo(1);
        Swc4jAstParam param = assertAst(
                function, function.getParams().get(0), Swc4jAstType.Param, 9, 18);
        Swc4jAstBindingIdent bindingIdent = assertAst(
                param, param.getPat().as(Swc4jAstBindingIdent.class), Swc4jAstType.BindingIdent, 9, 18);
        assertThat(bindingIdent.getId().getSym()).isEqualTo("v");
        assertThat(function.getBody().isPresent()).isTrue();
        Swc4jAstFunctionBody functionBody = assertAst(
                function, function.getBody().get(), Swc4jAstType.FunctionBody, 20, 22);
        assertThat(functionBody.getStmts()).isEmpty();
        assertSpan(code, script);
    }

    @Test
    public void testSetterRoundTrip() throws Swc4jCoreException {
        String code = "({ set a(v: number) { this._a = v; } })";
        // swc does not emit a space between the setter params and the body.
        String expectedCode = """
                ({
                  set a (v: number){
                    this._a = v;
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
