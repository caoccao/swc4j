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

package com.caoccao.swc4j.compiler.jdk17.ast.expr.callexpr;

import com.caoccao.swc4j.ast.expr.Swc4jAstCallExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstSuperPropExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ThisUtils;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Generates bytecode for super.method() calls.
 * Uses invokespecial to call the parent class method.
 */
public final class CallExpressionForSuperMethodProcessor extends BaseAstProcessor<Swc4jAstCallExpr> {
    /**
     * Constructs a new CallExpressionForSuperMethodProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public CallExpressionForSuperMethodProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    private MemberResolver.ResolvedMethod findMethod(Swc4jAstCallExpr callExpr, List<String> argTypes)
            throws Swc4jByteCodeCompilerException {
        String methodName = AstUtils.extractSuperPropertyName(
                getSourceCode(), (Swc4jAstSuperPropExpr) callExpr.getCallee());
        CompilationContext context = compiler.getMemory().getCompilationContext();
        String currentClass = context.getLexicalClassInternalName();
        if (currentClass == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), callExpr, "super.method() call outside of class context");
        }
        String superClass = ClassHierarchyUtils.getSuperClass(compiler, currentClass);
        MemberResolver.ResolvedMethod method =
                compiler.getMemberResolver().findMethod(callExpr, superClass, methodName, argTypes);
        String owner = superClass;
        if (method == null || method.methodInfo().isAbstract()) {
            // An interface can have the implementation
            for (String superType : ClassHierarchyUtils.getSuperTypes(compiler, currentClass)) {
                MemberResolver.ResolvedMethod interfaceMethod = superType.equals(superClass) ? null
                        : compiler.getMemberResolver().findMethod(callExpr, superType, methodName, argTypes);
                if (interfaceMethod != null && !interfaceMethod.methodInfo().isAbstract()) {
                    method = interfaceMethod;
                    owner = superType;
                    break;
                }
            }
        }
        if (method == null) {
            throw CallUtils.getNotFoundException(
                    compiler, callExpr, superClass.replace('/', '.') + "." + methodName, argTypes);
        }
        if (method.methodInfo().isAbstract()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), callExpr,
                    "Abstract method '" + methodName + "' of " + owner.replace('/', '.') + " cannot be called by super");
        }
        return new MemberResolver.ResolvedMethod(owner, method.methodInfo(), !owner.equals(superClass));
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstCallExpr callExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        List<String> argTypes = CallUtils.inferArgumentTypes(compiler, callExpr.getArgs(), "super method calls");
        MemberResolver.ResolvedMethod method = findMethod(callExpr, argTypes);
        MethodInfo methodInfo = method.methodInfo();
        if (!context.getLexicalClassInternalName().equals(classWriter.getClassName())) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), callExpr,
                    "super method calls are not supported in arrow functions");
        }
        if (methodInfo.isStatic() != context.isStaticContext()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), callExpr, "Method '" + methodInfo.methodName() + "' is "
                    + (methodInfo.isStatic() ? "static" : "not static"));
        }
        var cp = classWriter.getConstantPool();
        int methodRef = method.isInterface()
                ? cp.addInterfaceMethodRef(method.owner(), methodInfo.methodName(), methodInfo.descriptor())
                : cp.addMethodRef(method.owner(), methodInfo.methodName(), methodInfo.descriptor());
        if (!methodInfo.isStatic()) {
            ThisUtils.loadThis(compiler, code, classWriter);
        }
        CallUtils.generateArguments(compiler, code, classWriter, callExpr.getArgs(), argTypes, methodInfo);
        if (methodInfo.isStatic()) {
            code.invokestatic(methodRef);
        } else {
            code.invokespecial(methodRef);
        }
    }

    /**
     * Infer the type of the result of a super method call.
     *
     * @param callExpr the call
     * @return the descriptor
     * @throws Swc4jByteCodeCompilerException if there is no such method
     */
    public String inferType(Swc4jAstCallExpr callExpr) throws Swc4jByteCodeCompilerException {
        return findMethod(callExpr, CallUtils.inferArgumentTypes(compiler, callExpr.getArgs(), "super method calls"))
                .methodInfo().returnType();
    }
}
