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

package com.caoccao.swc4j.compiler.jdk17.ast.expr;

import com.caoccao.swc4j.ast.expr.Swc4jAstClassExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.expr.Swc4jAstNewExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassExprUtils;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Generates bytecode for constructor calls (new expressions).
 */
public final class NewExpressionProcessor extends BaseAstProcessor<Swc4jAstNewExpr> {
    /**
     * Constructs a new NewExpressionProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public NewExpressionProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstNewExpr newExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        Swc4jAstClassExpr classExpr = AstUtils.extractClassExpr(newExpr.getCallee());
        if (classExpr != null) {
            ClassExprUtils.ensureClassGenerated(compiler, classExpr, classWriter);
        }
        String internalName = getInternalName(newExpr);
        List<Swc4jAstExprOrSpread> args = newExpr.getArgs().orElse(List.of());
        List<String> argTypes = CallUtils.inferArgumentTypes(compiler, args, "constructor calls");
        MemberResolver.ResolvedMethod constructor =
                CallUtils.findConstructor(compiler, newExpr, internalName, args, argTypes);
        code.newInstance(classWriter.getConstantPool().addClass(internalName));
        code.dup();
        CallUtils.generateCall(compiler, code, classWriter, args, argTypes, constructor);
    }

    /**
     * Get the class of a new expression.
     *
     * @param newExpr the new expression
     * @return the internal name of the class
     * @throws Swc4jByteCodeCompilerException if the callee is not a class
     */
    public String getInternalName(Swc4jAstNewExpr newExpr) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr callee = newExpr.getCallee();
        Swc4jAstClassExpr classExpr = AstUtils.extractClassExpr(callee);
        if (classExpr != null) {
            return ClassExprUtils.prepareClassExpr(compiler, classExpr).internalName();
        }
        String qualifiedName = AstUtils.extractQualifiedName(callee);
        if (qualifiedName == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), newExpr,
                    "Only simple class names, qualified names, or class expressions supported in new expressions");
        }
        JavaTypeInfo typeInfo = compiler.getMemory().resolveJavaType(qualifiedName);
        if (typeInfo != null) {
            return typeInfo.getInternalName();
        }
        String resolvedName = compiler.getMemory().getScopedTypeAliasRegistry().resolve(qualifiedName);
        if (resolvedName == null) {
            String packagePrefix = compiler.getOptions().packagePrefix();
            resolvedName = qualifiedName.contains(".") || packagePrefix.isEmpty()
                    ? qualifiedName : packagePrefix + "." + qualifiedName;
        }
        return resolvedName.replace('.', '/');
    }
}
