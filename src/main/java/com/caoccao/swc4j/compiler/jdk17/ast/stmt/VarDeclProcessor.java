/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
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

package com.caoccao.swc4j.compiler.jdk17.ast.stmt;

import com.caoccao.swc4j.ast.enums.Swc4jAstVarDeclKind;
import com.caoccao.swc4j.ast.expr.Swc4jAstArrowExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstArrayPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.pat.Swc4jAstObjectPat;
import com.caoccao.swc4j.ast.stmt.Swc4jAstVarDecl;
import com.caoccao.swc4j.ast.stmt.Swc4jAstVarDeclarator;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.LocalVariable;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.PatternExtractionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueConversionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.VariableUtils;
import com.caoccao.swc4j.compiler.memory.CapturedVariable;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

/**
 * Generator for variable declarations, with destructuring patterns included.
 */
public final class VarDeclProcessor extends BaseAstProcessor<Swc4jAstVarDecl> {
    /**
     * Instantiates a new Var decl processor.
     *
     * @param compiler the compiler
     */
    public VarDeclProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstVarDecl varDecl,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        for (Swc4jAstVarDeclarator declarator : varDecl.getDecls()) {
            ISwc4jAstPat name = declarator.getName();
            if (name instanceof Swc4jAstBindingIdent bindingIdent) {
                generateBindingIdentDecl(code, classWriter, varDecl.getKind(), declarator, bindingIdent);
            } else if (name instanceof Swc4jAstArrayPat || name instanceof Swc4jAstObjectPat) {
                generatePatternDecl(code, classWriter, varDecl.getKind(), declarator, name);
            } else {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), name,
                        "The pattern of the declaration is not supported: " + AstUtils.getSourceText(compiler, name));
            }
        }
    }

    private void generateBindingIdentDecl(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstVarDeclKind kind,
            Swc4jAstVarDeclarator declarator,
            Swc4jAstBindingIdent bindingIdent) throws Swc4jByteCodeCompilerException {
        LocalVariable localVariable =
                compiler.getVariableAnalyzer().declareVariable(bindingIdent, declarator, kind);
        if (declarator.getInit().isEmpty()) {
            // A var without a value keeps the one that it has, for example in a loop
            if (kind != Swc4jAstVarDeclKind.Var) {
                CodeGeneratorUtils.loadDefaultValue(code, localVariable.type());
                VariableUtils.storeDeclaredValue(compiler, code, classWriter, bindingIdent, localVariable);
            }
            return;
        }
        ISwc4jAstExpr initExpr = declarator.getInit().get();
        ReturnTypeInfo variableTypeInfo = ReturnTypeInfo.of(
                getSourceCode(), declarator, localVariable.type(), localVariable.details().genericTypeInfo());
        if (AstUtils.stripParentheses(initExpr) instanceof Swc4jAstArrowExpr arrowExpr) {
            // The arrow function can call itself. It reads a variable with a holder like all other functions.
            compiler.getArrowExpressionProcessor().generate(
                    code, classWriter, arrowExpr, variableTypeInfo,
                    localVariable.needsHolder() ? null : new CapturedVariable(localVariable.name(), null,
                            localVariable.type(), false, localVariable.type(), false, localVariable.details()));
            ValueConversionUtils.convert(
                    compiler, code, classWriter, initExpr, code.getTopType(), localVariable.type());
        } else {
            compiler.getExpressionProcessor().generate(code, classWriter, initExpr, variableTypeInfo);
        }
        VariableUtils.storeDeclaredValue(compiler, code, classWriter, bindingIdent, localVariable);
    }

    private void generatePatternDecl(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstVarDeclKind kind,
            Swc4jAstVarDeclarator declarator,
            ISwc4jAstPat pat) throws Swc4jByteCodeCompilerException {
        if (declarator.getInit().isEmpty()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), declarator,
                    (pat instanceof Swc4jAstArrayPat ? "Array" : "Object") + " destructuring requires an initializer");
        }
        ISwc4jAstExpr initExpr = declarator.getInit().get();
        var typeAnn = compiler.getTypeResolver().getTypeAnn(pat);
        String type = typeAnn.isEmpty()
                ? null : compiler.getTypeResolver().mapTsTypeToDescriptor(typeAnn.get().getTypeAnn());
        GenericTypeInfo genericTypeInfo = typeAnn.isEmpty()
                ? compiler.getTypeResolver().inferGenericTypeInfo(initExpr)
                : compiler.getTypeResolver().extractGenericTypeInfo(typeAnn);
        if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(type)) {
            type = null;
        }
        String valueType = compiler.getExpressionProcessor().generateValue(
                code, classWriter, initExpr, type, type == null ? null : genericTypeInfo);
        PatternExtractionUtils.generateExtraction(
                compiler, code, classWriter, pat, new GenericTypeInfo.ElementType(valueType, genericTypeInfo), kind);
    }
}
