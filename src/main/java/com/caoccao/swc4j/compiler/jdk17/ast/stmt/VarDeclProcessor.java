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
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstArrayPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.pat.Swc4jAstObjectPat;
import com.caoccao.swc4j.ast.stmt.Swc4jAstVarDecl;
import com.caoccao.swc4j.ast.stmt.Swc4jAstVarDeclarator;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.LocalVariable;
import com.caoccao.swc4j.compiler.jdk17.LocalVariableTable;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.PatternExtractionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.VariableUtils;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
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
                if (declarator.getInit().isEmpty()) {
                    throw new Swc4jByteCodeCompilerException(getSourceCode(), declarator,
                            (name instanceof Swc4jAstArrayPat ? "Array" : "Object") + " destructuring requires an initializer");
                }
                compiler.getExpressionProcessor().generateValue(code, classWriter, declarator.getInit().get(), null);
                PatternExtractionUtils.generateExtraction(compiler, code, classWriter, name, varDecl.getKind());
            } else {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), name,
                        "Unsupported pattern type in variable declaration: " + name.getClass().getName());
            }
        }
    }

    private void generateBindingIdentDecl(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstVarDeclKind kind,
            Swc4jAstVarDeclarator declarator,
            Swc4jAstBindingIdent bindingIdent) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        LocalVariableTable localVariableTable = context.getLocalVariableTable();
        String name = bindingIdent.getId().getSym();
        LocalVariable localVariable = localVariableTable.enterDeclaration(bindingIdent);
        if (localVariable == null) {
            localVariable = compiler.getVariableAnalyzer().declareVariable(
                    bindingIdent,
                    compiler.getTypeResolver().extractType(bindingIdent, declarator.getInit()),
                    kind != Swc4jAstVarDeclKind.Const);
        }
        // The variable has a value already if a nested function captured it or if it is a var in a nested block
        boolean isInitialized = context.isEarlyDeclaration(bindingIdent)
                || localVariableTable.getHoistedVariables().contains(localVariable);
        if (declarator.getInit().isEmpty()) {
            if (!isInitialized) {
                VariableUtils.storeDefaultValue(code, classWriter, localVariable);
            }
            return;
        }
        ReturnTypeInfo variableTypeInfo = ReturnTypeInfo.of(
                getSourceCode(), declarator, localVariable.type(), context.getGenericTypeInfoMap().get(name));
        if (AstUtils.stripParentheses(declarator.getInit().get()) instanceof Swc4jAstArrowExpr arrowExpr) {
            // A recursive function without a holder for its variable refers to itself
            compiler.getArrowExpressionProcessor().generate(
                    code, classWriter, arrowExpr, variableTypeInfo, localVariable.needsHolder() ? null : name);
        } else {
            compiler.getExpressionProcessor().generate(code, classWriter, declarator.getInit().get(), variableTypeInfo);
        }
        if (isInitialized && localVariable.needsHolder()) {
            // The nested functions have the holder already
            VariableUtils.storeInHolder(compiler, code, classWriter, bindingIdent, name, localVariable.type());
        } else {
            VariableUtils.storeInitialValue(code, classWriter, localVariable);
        }
    }
}
